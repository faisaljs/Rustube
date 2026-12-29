// All Android calls use framework classes, so the APK needs no Java or Kotlin bytecode.
use anyhow::{Context, Result, ensure};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JObject, JString, JValue},
};
use std::{
    fs::File,
    os::fd::FromRawFd,
    path::{Path, PathBuf},
    sync::Arc,
};
use winit::platform::android::activity::AndroidApp;

#[derive(Clone)]
pub struct Android {
    vm: Arc<JavaVM>,
    activity: GlobalRef,
    pub root: PathBuf,
    pub libs: PathBuf,
}

fn string(env: &mut JNIEnv, obj: JObject) -> Result<String> {
    if obj.is_null() {
        return Ok(String::new());
    }
    let s = JString::from(obj);
    Ok(env.get_string(&s)?.into())
}

fn as_text(env: &mut JNIEnv, obj: JObject) -> Result<String> {
    if obj.is_null() {
        return Ok(String::new());
    }
    let s = env
        .call_method(obj, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    string(env, s)
}

impl Android {
    pub fn new(app: &AndroidApp) -> Result<Self> {
        // NativeActivity owns both pointers. Hold our own global reference across workers.
        let vm = Arc::new(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast())? });
        let mut env = vm.attach_current_thread()?;
        let activity =
            env.new_global_ref(unsafe { JObject::from_raw(app.activity_as_ptr().cast()) })?;
        let info = env
            .call_method(
                &activity,
                "getApplicationInfo",
                "()Landroid/content/pm/ApplicationInfo;",
                &[],
            )?
            .l()?;
        let lib = env
            .get_field(info, "nativeLibraryDir", "Ljava/lang/String;")?
            .l()?;
        let libs = PathBuf::from(string(&mut env, lib)?);
        let root = app.internal_data_path().context("Missing app storage")?;
        std::fs::create_dir_all(&root)?;
        drop(env);
        Ok(Self {
            vm,
            activity,
            root,
            libs,
        })
    }

    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Result<T> {
        let mut env = self.vm.attach_current_thread()?;
        let result = env.with_local_frame(48, |e| f(e, self.activity.as_obj()));
        if env.exception_check()? {
            env.exception_clear()?;
        }
        result
    }

    pub fn task(&self) -> Result<(i32, bool)> {
        self.call(|e, a| {
            Ok((
                e.call_method(a, "getTaskId", "()I", &[])?.i()?,
                e.call_method(a, "isTaskRoot", "()Z", &[])?.z()?,
            ))
        })
    }

    // A share can start on the sender's back stack. Raise our own launcher task
    // before finishing the temporary activity so Back never discards the queue.
    pub fn show_launcher(&self, separate_task: bool) -> Result<()> {
        self.call(|e, a| {
            let pm = e
                .call_method(
                    a,
                    "getPackageManager",
                    "()Landroid/content/pm/PackageManager;",
                    &[],
                )?
                .l()?;
            let package = e
                .call_method(a, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?;
            let intent = e
                .call_method(
                    pm,
                    "getLaunchIntentForPackage",
                    "(Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&package).into()],
                )?
                .l()?;
            ensure!(!intent.is_null(), "Missing Rustube launcher");
            const NEW_TASK: i32 = 0x10000000;
            const SINGLE_TOP: i32 = 0x20000000;
            const MULTIPLE_TASK: i32 = 0x08000000;
            let flags = NEW_TASK
                | if separate_task {
                    MULTIPLE_TASK
                } else {
                    SINGLE_TOP
                };
            e.call_method(
                &intent,
                "addFlags",
                "(I)Landroid/content/Intent;",
                &[JValue::Int(flags)],
            )?;
            e.call_method(
                a,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[(&intent).into()],
            )?;
            Ok(())
        })
    }

    pub fn shared(&self) -> Result<Option<String>> {
        self.call(|e, a| {
            let intent = e
                .call_method(a, "getIntent", "()Landroid/content/Intent;", &[])?
                .l()?;
            let action = e
                .call_method(&intent, "getAction", "()Ljava/lang/String;", &[])?
                .l()?;
            let action = string(e, action)?;
            if !matches!(
                action.as_str(),
                "android.intent.action.SEND"
                    | "android.intent.action.SEND_MULTIPLE"
                    | "android.intent.action.VIEW"
            ) {
                return Ok(None);
            }
            let mut parts = Vec::new();
            let key = e.new_string("android.intent.extra.TEXT")?;
            if action == "android.intent.action.SEND" {
                let value = e
                    .call_method(
                        &intent,
                        "getCharSequenceExtra",
                        "(Ljava/lang/String;)Ljava/lang/CharSequence;",
                        &[(&key).into()],
                    )?
                    .l()?;
                parts.push(as_text(e, value)?);
            } else if action == "android.intent.action.SEND_MULTIPLE" {
                let list = e
                    .call_method(
                        &intent,
                        "getCharSequenceArrayListExtra",
                        "(Ljava/lang/String;)Ljava/util/ArrayList;",
                        &[(&key).into()],
                    )?
                    .l()?;
                if !list.is_null() {
                    let size = e.call_method(&list, "size", "()I", &[])?.i()?;
                    for i in 0..size.min(50) {
                        parts.push(e.with_local_frame(6, |e| -> Result<String> {
                            let value = e
                                .call_method(&list, "get", "(I)Ljava/lang/Object;", &[i.into()])?
                                .l()?;
                            as_text(e, value)
                        })?);
                    }
                }
            }
            let data = e
                .call_method(&intent, "getDataString", "()Ljava/lang/String;", &[])?
                .l()?;
            parts.push(string(e, data)?);
            let clip = e
                .call_method(&intent, "getClipData", "()Landroid/content/ClipData;", &[])?
                .l()?;
            if !clip.is_null() {
                let count = e.call_method(&clip, "getItemCount", "()I", &[])?.i()?;
                for n in 0..count.min(50) {
                    let (text, uri) = e.with_local_frame(10, |e| -> Result<_> {
                        let item = e
                            .call_method(
                                &clip,
                                "getItemAt",
                                "(I)Landroid/content/ClipData$Item;",
                                &[n.into()],
                            )?
                            .l()?;
                        let text = e
                            .call_method(&item, "getText", "()Ljava/lang/CharSequence;", &[])?
                            .l()?;
                        let uri = e
                            .call_method(&item, "getUri", "()Landroid/net/Uri;", &[])?
                            .l()?;
                        Ok((as_text(e, text)?, as_text(e, uri)?))
                    })?;
                    parts.extend([text, uri]);
                }
            }
            parts.retain(|p| !p.trim().is_empty());
            parts.dedup();
            Ok(Some(parts.join(" ").chars().take(65536).collect()))
        })
    }

    pub fn animations_enabled(&self) -> bool {
        self.call(|e, _| {
            Ok(e.call_static_method(
                "android/animation/ValueAnimator",
                "areAnimatorsEnabled",
                "()Z",
                &[],
            )?
            .z()?)
        })
        .unwrap_or(true)
    }

    pub fn paste(&self) -> Result<String> {
        self.call(|e, a| {
            let key = e.new_string("clipboard")?;
            let manager = e
                .call_method(
                    a,
                    "getSystemService",
                    "(Ljava/lang/String;)Ljava/lang/Object;",
                    &[(&key).into()],
                )?
                .l()?;
            let clip = e
                .call_method(
                    manager,
                    "getPrimaryClip",
                    "()Landroid/content/ClipData;",
                    &[],
                )?
                .l()?;
            ensure!(!clip.is_null(), "Copy a link first.");
            let item = e
                .call_method(
                    clip,
                    "getItemAt",
                    "(I)Landroid/content/ClipData$Item;",
                    &[JValue::Int(0)],
                )?
                .l()?;
            let value = e
                .call_method(item, "getText", "()Ljava/lang/CharSequence;", &[])?
                .l()?;
            as_text(e, value)
        })
    }

    #[cfg(feature = "github-updates")]
    pub fn read_update(&self, uri: &str) -> Result<File> {
        self.call(|e, a| {
            let resolver = e
                .call_method(
                    a,
                    "getContentResolver",
                    "()Landroid/content/ContentResolver;",
                    &[],
                )?
                .l()?;
            let raw = e.new_string(uri)?;
            let url = e
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[(&raw).into()],
                )?
                .l()?;
            let mode = e.new_string("r")?;
            let parcel = e
                .call_method(
                    resolver,
                    "openFileDescriptor",
                    "(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;",
                    &[(&url).into(), (&mode).into()],
                )?
                .l()?;
            let fd = e.call_method(parcel, "detachFd", "()I", &[])?.i()?;
            ensure!(fd >= 0, "Cannot read the update");
            // detachFd transfers ownership from the ParcelFileDescriptor.
            Ok(unsafe { File::from_raw_fd(fd) })
        })
    }

    #[cfg(feature = "github-updates")]
    pub fn production(&self) -> bool {
        self.call(|e, a| {
            let package = e
                .call_method(a, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?;
            Ok(string(e, package)? == "io.github.faisaljs.rustube")
        })
        .unwrap_or(false)
    }

    #[cfg(feature = "github-updates")]
    pub fn verify_update(&self, path: &Path, version: &str) -> Result<()> {
        use jni::objects::{JByteArray, JObjectArray};
        self.call(|e, a| {
            let pm = e
                .call_method(
                    a,
                    "getPackageManager",
                    "()Landroid/content/pm/PackageManager;",
                    &[],
                )?
                .l()?;
            let installed = e
                .call_method(a, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?;
            let current = e
                .call_method(
                    &pm,
                    "getPackageInfo",
                    "(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;",
                    &[(&installed).into(), 0.into()],
                )?
                .l()?;
            let path = e.new_string(path.to_string_lossy())?;
            // GET_SIGNING_CERTIFICATES
            let apk = e
                .call_method(
                    &pm,
                    "getPackageArchiveInfo",
                    "(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;",
                    &[(&path).into(), JValue::Int(0x08000000)],
                )?
                .l()?;
            ensure!(!apk.is_null(), "Cannot inspect APK");
            let pkg = e
                .get_field(&apk, "packageName", "Ljava/lang/String;")?
                .l()?;
            let name = e
                .get_field(&apk, "versionName", "Ljava/lang/String;")?
                .l()?;
            ensure!(
                string(e, pkg)? == string(e, installed)?
                    && string(e, name)? == version
                    && e.call_method(&apk, "getLongVersionCode", "()J", &[])?.j()?
                        > e.call_method(&current, "getLongVersionCode", "()J", &[])?
                            .j()?,
                "Unexpected app or version"
            );
            let signing = e
                .get_field(&apk, "signingInfo", "Landroid/content/pm/SigningInfo;")?
                .l()?;
            let certs = JObjectArray::from(
                e.call_method(
                    signing,
                    "getApkContentsSigners",
                    "()[Landroid/content/pm/Signature;",
                    &[],
                )?
                .l()?,
            );
            ensure!(e.get_array_length(&certs)? == 1, "Unexpected signer count");
            let cert = e.get_object_array_element(&certs, 0)?;
            let bytes = JByteArray::from(e.call_method(cert, "toByteArray", "()[B", &[])?.l()?);
            ensure!(
                crate::updates::sha256(&e.convert_byte_array(bytes)?)
                    == include_str!("../release-cert.sha256").trim(),
                "Wrong signing certificate"
            );
            Ok(())
        })
    }

    pub fn open(&self, uri: &str, mime: &str) -> Result<()> {
        self.call(|e, a| {
            let action = e.new_string("android.intent.action.VIEW")?;
            let intent = e.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[(&action).into()],
            )?;
            let value = e.new_string(uri)?;
            let url = e
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[(&value).into()],
                )?
                .l()?;
            let kind = e.new_string(mime)?;
            e.call_method(
                &intent,
                "setDataAndType",
                "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
                &[(&url).into(), (&kind).into()],
            )?;
            e.call_method(
                &intent,
                "addFlags",
                "(I)Landroid/content/Intent;",
                &[JValue::Int(1)],
            )?;
            e.call_method(
                a,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[(&intent).into()],
            )?;
            Ok(())
        })
    }

    pub fn publish(&self, file: &Path, name: &str, mime: &str) -> Result<String> {
        self.call(|e,a| {
            let resolver = e.call_method(a,"getContentResolver","()Landroid/content/ContentResolver;",&[])?.l()?;
            let downloads = e.get_static_field("android/provider/MediaStore$Downloads","EXTERNAL_CONTENT_URI","Landroid/net/Uri;")?.l()?;
            let values = e.new_object("android/content/ContentValues","()V",&[])?;
            for (key,value) in [("_display_name",name),("mime_type",mime),("relative_path","Download/Rustube"),("is_pending","1")] {
                let k = e.new_string(key)?;
                let v = e.new_string(value)?;
                e.call_method(&values,"put","(Ljava/lang/String;Ljava/lang/String;)V",&[(&k).into(),(&v).into()])?;
            }
            let uri = e.call_method(&resolver,"insert","(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",&[(&downloads).into(),(&values).into()])?.l()?;
            ensure!(!uri.is_null(),"Could not create the download.");
            let mut write = || -> Result<()> {
                let mode = e.new_string("w")?;
                let parcel = e.call_method(&resolver,"openFileDescriptor","(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;",&[(&uri).into(),(&mode).into()])?.l()?;
                ensure!(!parcel.is_null(), "Cannot open the download.");
                let fd = e.call_method(parcel,"detachFd","()I",&[])?.i()?;
                ensure!(fd >= 0, "Cannot write to Downloads.");
                // detachFd transfers ownership of this descriptor to Rust.
                let mut output = unsafe { File::from_raw_fd(fd) };
                let mut input = File::open(file)?;
                let length = input.metadata()?.len();
                ensure!(length > 0 && std::io::copy(&mut input,&mut output)? == length,"Incomplete download.");
                output.sync_all()?;
                drop(output);
                e.call_method(&values,"clear","()V",&[])?;
                let key = e.new_string("is_pending")?;
                let ready = e.new_string("0")?;
                e.call_method(&values,"put","(Ljava/lang/String;Ljava/lang/String;)V",&[(&key).into(),(&ready).into()])?;
                let count = e.call_method(&resolver,"update","(Landroid/net/Uri;Landroid/content/ContentValues;Ljava/lang/String;[Ljava/lang/String;)I",&[(&uri).into(),(&values).into(),(&JObject::null()).into(),(&JObject::null()).into()])?.i()?;
                ensure!(count == 1, "Cannot finish saving the file.");
                Ok(())
            };
            if let Err(err) = (write)() {
                e.exception_clear()?;
                let _ = e.call_method(&resolver,"delete","(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I",&[(&uri).into(),(&JObject::null()).into(),(&JObject::null()).into()]);
                return Err(err);
            }
            as_text(e, uri)
        })
    }
}

impl Android {
    pub fn share_file(&self, uri: &str, mime: &str) -> Result<()> {
        self.call(|e, a| {
            let action = e.new_string("android.intent.action.SEND")?;
            let intent = e.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[(&action).into()],
            )?;
            let kind = e.new_string(mime)?;
            e.call_method(
                &intent,
                "setType",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[(&kind).into()],
            )?;
            let raw = e.new_string(uri)?;
            let url = e
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[(&raw).into()],
                )?
                .l()?;
            let key = e.new_string("android.intent.extra.STREAM")?;
            e.call_method(
                &intent,
                "putExtra",
                "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
                &[(&key).into(), (&url).into()],
            )?;
            e.call_method(
                &intent,
                "addFlags",
                "(I)Landroid/content/Intent;",
                &[JValue::Int(1)],
            )?;
            let chooser = e
                .call_static_method(
                    "android/content/Intent",
                    "createChooser",
                    "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                    &[(&intent).into(), (&JObject::null()).into()],
                )?
                .l()?;
            e.call_method(
                a,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[(&chooser).into()],
            )?;
            Ok(())
        })
    }
    // Only request a small MediaStore preview of a file the app has already saved.
    pub fn thumbnail(&self, uri: &str) -> Result<eframe::egui::ColorImage> {
        self.call(|e,a|{
            let resolver=e.call_method(a,"getContentResolver","()Landroid/content/ContentResolver;",&[])?.l()?;
            let raw=e.new_string(uri)?;
            let url=e.call_static_method("android/net/Uri","parse","(Ljava/lang/String;)Landroid/net/Uri;",&[(&raw).into()])?.l()?;
            let size=e.new_object("android/util/Size","(II)V",&[JValue::Int(180),JValue::Int(132)])?;
            let bitmap=e.call_method(resolver,"loadThumbnail","(Landroid/net/Uri;Landroid/util/Size;Landroid/os/CancellationSignal;)Landroid/graphics/Bitmap;",&[(&url).into(),(&size).into(),(&JObject::null()).into()])?.l()?;
            let w=e.call_method(&bitmap,"getWidth","()I",&[])?.i()?;
            let h=e.call_method(&bitmap,"getHeight","()I",&[])?.i()?;
            ensure!((1..=640).contains(&w)&&(1..=640).contains(&h),"Invalid preview dimensions");
            let pixels=e.new_int_array(w*h)?;
            e.call_method(&bitmap,"getPixels","([IIIIIII)V",&[(&pixels).into(),0.into(),w.into(),0.into(),0.into(),w.into(),h.into()])?;
            let mut argb=vec![0i32;(w*h) as usize];
            e.get_int_array_region(pixels,0,&mut argb)?;
            e.call_method(&bitmap,"recycle","()V",&[])?;
            let rgba=argb.into_iter().flat_map(|color|color.rotate_left(8).to_be_bytes()).collect::<Vec<u8>>();
            Ok(eframe::egui::ColorImage::from_rgba_unmultiplied([w as usize,h as usize],&rgba))
        })
    }
}
