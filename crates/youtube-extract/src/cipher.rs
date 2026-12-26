use crate::error::{ExtractError, Result};
use boa_engine::{Context, Source};
use regex::Regex;
use std::sync::LazyLock;

static PLAYER_JS_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"/s/player/[a-f0-9]+/player_ias[^"\s]*\.js"#).unwrap()
});

static WATCH_UA: &str =
    "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

#[derive(Debug, Clone)]
pub struct SigFunction {
    pub helper_code: String,
    pub sig_code: String,
    pub sig_name: String,
}

#[derive(Debug, Clone)]
pub struct NFunction {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerCipher {
    pub sig: Option<SigFunction>,
    pub n: Option<NFunction>,
}

#[derive(Debug, Clone)]
struct FunctionDef {
    name: String,
    full: String,
    body: String,
}

pub async fn fetch_player_js(http: &reqwest::Client, video_id: &str) -> Result<String> {
    let watch_url = format!(
        "https://www.youtube.com/watch?v={}&bpctr=9999999999&has_verified=1",
        video_id
    );
    let resp = http
        .get(&watch_url)
        .header("User-Agent", WATCH_UA)
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await?;

    let html = resp.text().await?;

    let path = PLAYER_JS_URL_RE
        .find(&html)
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| ExtractError::Cipher("player.js url not found in watch page".into()))?;

    let full_url = format!("https://www.youtube.com{}", path);

    let js_resp = http
        .get(&full_url)
        .header("User-Agent", WATCH_UA)
        .send()
        .await?;

    if !js_resp.status().is_success() {
        return Err(ExtractError::Cipher(format!(
            "player.js fetch failed: {}",
            js_resp.status()
        )));
    }

    Ok(js_resp.text().await?)
}

pub fn extract_cipher(player_js: &str) -> Result<PlayerCipher> {
    let functions = find_functions(player_js);

    let n_fn = functions
        .iter()
        .find(|f| f.body.contains("fromCharCode(110)"))
        .cloned();

    let sig_fn = functions
        .iter()
        .find(|f| {
            !f.body.contains("fromCharCode(110)")
                && (f.body.contains("split(\"\")") || f.body.contains("split('')"))
                && f.body.contains("join(")
        })
        .cloned();

    if n_fn.is_none() && sig_fn.is_none() {
        return Err(ExtractError::Cipher(
            "no sig or n function found in player.js".into(),
        ));
    }

    let sig = sig_fn.and_then(|f| {
        let helper = find_helper(player_js, &f.body);
        Some(SigFunction {
            helper_code: helper.map(|(_, def)| def).unwrap_or_default(),
            sig_code: f.full.clone(),
            sig_name: f.name.clone(),
        })
    });

    let n = n_fn.map(|f| NFunction {
        code: f.full.clone(),
        name: f.name.clone(),
    });

    Ok(PlayerCipher { sig, n })
}

impl SigFunction {
    pub fn decode(&self, sig: &str) -> Result<String> {
        let mut ctx = Context::default();
        let mut program = String::new();

        if !self.helper_code.is_empty() {
            program.push_str(&self.helper_code);
            program.push('\n');
        }

        if self.sig_code.starts_with("function ") {
            program.push_str(&self.sig_code);
        } else {
            program.push_str(&self.sig_code);
        }

        program.push('\n');
        program.push_str(&self.sig_name);
        program.push('(');
        program.push_str(&quote_js_string(sig));
        program.push(')');

        let result = ctx
            .eval(Source::from_bytes(&program))
            .map_err(|e| ExtractError::Js(e.to_string()))?;

        let decoded = result
            .to_string(&mut ctx)
            .map_err(|e| ExtractError::Js(e.to_string()))?
            .to_std_string_escaped();

        Ok(decoded)
    }
}

impl NFunction {
    pub fn decode(&self, n: &str) -> Result<String> {
        let mut ctx = Context::default();
        let program = format!(
            "{}\n{}({})",
            self.code,
            self.name,
            quote_js_string(n)
        );

        let result = ctx
            .eval(Source::from_bytes(&program))
            .map_err(|e| ExtractError::Js(e.to_string()))?;

        let decoded = result
            .to_string(&mut ctx)
            .map_err(|e| ExtractError::Js(e.to_string()))?
            .to_std_string_escaped();

        Ok(decoded)
    }
}

fn quote_js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn find_functions(js: &str) -> Vec<FunctionDef> {
    let mut results = Vec::new();
    let bytes = js.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if js[i..].starts_with("function") {
            let before_ok = i == 0
                || (!bytes[i - 1].is_ascii_alphanumeric()
                    && bytes[i - 1] != b'_'
                    && bytes[i - 1] != b'$');

            if !before_ok {
                i += 8;
                continue;
            }

            let mut j = i + 8;

            while j < len && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\n') {
                j += 1;
            }

            let name_start = j;
            while j < len
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'$')
            {
                j += 1;
            }
            let name = &js[name_start..j];

            while j < len && bytes[j] != b'(' {
                if bytes[j] != b' ' && bytes[j] != b'\t' {
                    break;
                }
                j += 1;
            }

            if j >= len || bytes[j] != b'(' {
                i += 8;
                continue;
            }

            let mut p_depth = 0i32;
            while j < len {
                match bytes[j] {
                    b'(' => p_depth += 1,
                    b')' => {
                        p_depth -= 1;
                        if p_depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }

            while j < len && (bytes[j] == b' ' || bytes[j] == b'\t' || bytes[j] == b'\n') {
                j += 1;
            }

            if j >= len || bytes[j] != b'{' {
                i += 8;
                continue;
            }

            let brace_start = j;
            let mut b_depth = 0i32;
            while j < len {
                if bytes[j] == b'"' || bytes[j] == b'\'' || bytes[j] == b'`' {
                    let quote = bytes[j];
                    j += 1;
                    while j < len && bytes[j] != quote {
                        if bytes[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                match bytes[j] {
                    b'{' => b_depth += 1,
                    b'}' => {
                        b_depth -= 1;
                        if b_depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }

            if !name.is_empty() {
                results.push(FunctionDef {
                    name: name.to_string(),
                    full: js[i..j].to_string(),
                    body: js[brace_start..j].to_string(),
                });
            }

            i = j;
            continue;
        }
        i += 1;
    }

    results
}

fn find_helper(js: &str, sig_body: &str) -> Option<(String, String)> {
    let ref_re = Regex::new(r"([A-Za-z_$][A-Za-z0-9_$]*)\s*\.").unwrap();

    for cap in ref_re.captures_iter(sig_body) {
        let name = cap.get(1).unwrap().as_str();

        if matches!(
            name,
            "function" | "String" | "Array" | "Math" | "Object" | "JSON" | "window" | "this"
        ) {
            continue;
        }

        let pattern = format!(
            r#"(?:var\s+|let\s+|const\s+)?{}\s*=\s*\{{"#,
            regex::escape(name)
        );
        let re = Regex::new(&pattern).unwrap();

        if let Some(m) = re.find(js) {
            let start = m.start();
            let brace_pos = js[start..].find('{').map(|p| start + p)?;
            let end = find_matching_brace(js, brace_pos)?;
            let obj_def = &js[start..end];

            if obj_def.contains("reverse")
                || obj_def.contains("splice")
                || obj_def.contains("push")
            {
                return Some((name.to_string(), obj_def.to_string()));
            }
        }
    }

    None
}

fn find_matching_brace(js: &str, open_pos: usize) -> Option<usize> {
    let bytes = js.as_bytes();
    let len = bytes.len();
    let mut depth = 0i32;
    let mut i = open_pos;

    while i < len {
        if bytes[i] == b'"' || bytes[i] == b'\'' || bytes[i] == b'`' {
            let quote = bytes[i];
            i += 1;
            while i < len && bytes[i] != quote {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }

    None
}