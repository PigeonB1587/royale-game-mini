//! Android's Java activity hands over the app-private directory and installed APK.
#![deny(unsafe_op_in_unsafe_fn)]

use jni::{
    EnvUnowned,
    errors::ThrowRuntimeExAndDefault,
    jni_str,
    objects::{JClass, JString},
    strings::JNIString,
};
use macroquad::prelude::*;
use std::{path::PathBuf, sync::OnceLock};

static APK: OnceLock<PathBuf> = OnceLock::new();

// SAFETY: this symbol implements RoyaleActivity.configureStorage with the JNI ABI.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_royalegamemini_app_RoyaleActivity_configureStorage<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    files: JString<'local>,
    apk: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let files = files.try_to_string(env)?;
        let apk = apk.try_to_string(env)?;
        // All existing relative reads and writes now resolve inside the app sandbox.
        if let Err(error) = std::env::set_current_dir(&files) {
            let message = JNIString::new(format!("{files}: {error}"));
            env.throw_new(jni_str!("java/io/IOException"), message)?;
            return Ok(());
        }
        let _ = APK.set(apk.into());
        inputbox::backend::Android::initialize(env)
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

// SAFETY: Miniquad 0.4.11 calls this C entry point from its activityOnCreate callback.
#[unsafe(no_mangle)]
pub extern "C" fn quad_main() {
    super::main();
}

pub(super) async fn prepare() {
    let result = match std::thread::Builder::new()
        .name("apk-resources".into())
        .spawn(|| {
            let apk = APK
                .get()
                .ok_or("Android did not supply the installed APK path")?;
            crate::android_resources::install(apk, std::path::Path::new("."))
                .map_err(|error| error.to_string())
        }) {
        Ok(worker) => {
            while !worker.is_finished() {
                frame("Preparing game resources", "First launch may take a moment").await;
            }
            worker
                .join()
                .unwrap_or_else(|_| Err("Resource worker stopped unexpectedly".into()))
        }
        Err(error) => Err(format!("Cannot start resource worker: {error}")),
    };
    if let Err(error) = result {
        macroquad::logging::error!("Android resource setup failed: {error}");
        loop {
            frame(
                "Could not prepare game resources",
                "Check free space, then close and reopen the app.",
            )
            .await;
        }
    }
}

async fn frame(title: &str, detail: &str) {
    clear_background(color_u8!(198, 227, 255, 255));
    let size = (screen_height() / 20.).clamp(20., 58.);
    draw_text(title, size, size * 2., size, DARKGRAY);
    draw_text(detail, size, size * 3.2, size * 0.72, DARKGRAY);
    next_frame().await;
}
