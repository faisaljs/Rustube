//! Android system state is sampled on focus/resize and occasionally during use.
//! No continuous repaint timer or background sensors.
use super::*;
use crate::settings::Theme;
use std::sync::mpsc::Receiver;

#[derive(Default, Clone, Copy)]
pub(super) struct Device {
    pub free: Option<(u64, u64)>,
    pub clipboard: bool,
    pub night: bool,
    pub saver: bool,
    motion: bool,
    pub insets: [f32; 4],
}
#[derive(Default)]
pub(super) struct Monitor {
    pub state: Device,
    pending: Option<Receiver<Device>>,
    last: Option<Instant>,
    size: Vec2,
    focused: bool,
    bars: Option<bool>,
    layout: Option<Receiver<[f32; 4]>>,
    last_layout: Option<Instant>,
}

impl Monitor {
    pub fn update(&mut self, ui: &Ui, android: &Android, theme: Theme, system_motion: &mut bool) {
        let focused = ui.input(|i| i.focused);
        // Android's first insets arrive asynchronously, after the launch frame.
        if self.last_layout.is_none() && self.state.insets == [0.; 4] {
            self.state.insets[1] = 24.;
        }
        let refresh = focused && !self.focused || self.size != ui.max_rect().size();
        self.focused = focused;
        self.size = ui.max_rect().size();
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(device) => {
                    *system_motion = device.motion;
                    self.state = Device {
                        insets: self.state.insets,
                        ..device
                    };
                    self.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.pending = None,
                _ => (),
            }
        }
        if refresh {
            self.last = None;
        }
        if focused
            && self.pending.is_none()
            && self
                .last
                .is_none_or(|t| t.elapsed() > Duration::from_secs(4))
        {
            self.last = Some(Instant::now());
            let (tx, rx) = std::sync::mpsc::channel();
            let context = ui.ctx().clone();
            let phone = android.clone();
            self.pending = Some(rx);
            let _ = std::thread::Builder::new()
                .name("device-state".into())
                .spawn(move || {
                    let mut state = Device {
                        motion: phone.animations_enabled(),
                        ..Default::default()
                    };
                    let _ = phone.call(|e, a| {
                        let root = e
                            .call_static_method(
                                "android/os/Environment",
                                "getExternalStorageDirectory",
                                "()Ljava/io/File;",
                                &[],
                            )?
                            .l()?;
                        let free = e.call_method(&root, "getUsableSpace", "()J", &[])?.j()?;
                        let total = e.call_method(&root, "getTotalSpace", "()J", &[])?.j()?;
                        if total > 0 && free >= 0 {
                            state.free = Some((free as u64, total as u64));
                        }
                        let res = e
                            .call_method(
                                a,
                                "getResources",
                                "()Landroid/content/res/Resources;",
                                &[],
                            )?
                            .l()?;
                        let config = e
                            .call_method(
                                res,
                                "getConfiguration",
                                "()Landroid/content/res/Configuration;",
                                &[],
                            )?
                            .l()?;
                        state.night = e.get_field(config, "uiMode", "I")?.i()? & 0x30 == 0x20;
                        for (key, method, out) in [
                            ("power", "isPowerSaveMode", &mut state.saver),
                            ("clipboard", "hasPrimaryClip", &mut state.clipboard),
                        ] {
                            let key = e.new_string(key)?;
                            let manager = e
                                .call_method(
                                    a,
                                    "getSystemService",
                                    "(Ljava/lang/String;)Ljava/lang/Object;",
                                    &[(&key).into()],
                                )?
                                .l()?;
                            if !manager.is_null() {
                                *out = e.call_method(manager, method, "()Z", &[])?.z()?;
                            }
                        }
                        Ok(())
                    });
                    let _ = tx.send(state);
                    context.request_repaint();
                });
        }
        // Android can dismiss the IME without sending Escape to NativeActivity.
        // Sample only layout while editing, independent of storage/service work.
        if let Some(rx) = &self.layout {
            match rx.try_recv() {
                Ok(insets) => {
                    if self.state.insets[3] > 96. && insets[3] <= 96. {
                        ui.memory_mut(|m| m.stop_text_input());
                    }
                    self.state.insets = insets;
                    self.layout = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.layout = None,
                _ => (),
            }
        }
        if refresh {
            self.last_layout = None;
        }
        let editing = ui.ctx().egui_wants_keyboard_input() || self.state.insets[3] > 96.;
        let interval = if editing {
            Duration::from_millis(280)
        } else {
            Duration::from_secs(4)
        };
        if focused && editing {
            ui.ctx().request_repaint_after(interval);
        }
        if focused
            && self.layout.is_none()
            && self.last_layout.is_none_or(|t| t.elapsed() >= interval)
            && let Some(app) = android.app.as_ref()
        {
            let (tx, rx) = std::sync::mpsc::channel();
            self.layout = Some(rx);
            self.last_layout = Some(Instant::now());
            let phone = android.clone();
            let context = ui.ctx().clone();
            let mut edges = self.state.insets;
            let ppp = context.pixels_per_point();
            app.run_on_java_main_thread(Box::new(move || {
                let _ = phone.call(|e, a| {
                    let window = e
                        .call_method(a, "getWindow", "()Landroid/view/Window;", &[])?
                        .l()?;
                    let view = e
                        .call_method(window, "getDecorView", "()Landroid/view/View;", &[])?
                        .l()?;
                    let insets = e
                        .call_method(
                            view,
                            "getRootWindowInsets",
                            "()Landroid/view/WindowInsets;",
                            &[],
                        )?
                        .l()?;
                    if !insets.is_null() {
                        for (i, edge) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
                            edges[i] = e
                                .call_method(
                                    &insets,
                                    format!("getSystemWindowInset{edge}"),
                                    "()I",
                                    &[],
                                )?
                                .i()? as f32
                                / ppp;
                        }
                    }
                    Ok(())
                });

                let _ = tx.send(edges);
                context.request_repaint();
            }));
        }
        let light = theme::resolve(theme, self.state.night) == Theme::Light;
        if self.bars != Some(light)
            && let Some(app) = android.app.as_ref()
        {
            self.bars = Some(light);
            let phone = android.clone();
            app.run_on_java_main_thread(Box::new(move || {
                let _ = phone.call(|e, a| {
                    let window = e
                        .call_method(a, "getWindow", "()Landroid/view/Window;", &[])?
                        .l()?;
                    let view = e
                        .call_method(window, "getDecorView", "()Landroid/view/View;", &[])?
                        .l()?;
                    let flags = e
                        .call_method(&view, "getSystemUiVisibility", "()I", &[])?
                        .i()?;
                    // Stable edge-to-edge layout, retaining any unrelated flags.
                    let mask = 0x2000 | 0x10;
                    let value = (flags & !mask) | 0x700 | if light { mask } else { 0 };
                    e.call_method(view, "setSystemUiVisibility", "(I)V", &[value.into()])?;
                    Ok(())
                });
            }));
        }
    }
}
