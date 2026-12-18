//! Android only: give cpal's AAudio host the app's `Context`.
//!
//! cpal opens every AAudio output stream through `ndk_context::android_context()` (it reads the
//! `aaudio.mixer_bursts` system property through JNI), and that function panics until someone has
//! set the context. An app built on `android-activity` sets it at start; this library is loaded
//! through JNA, so nothing does, and without this Play could not open the output on a phone.
//!
//! This is not one of the six C functions: it is a JNI method of `app.loki.soundthere.EngineAudio`
//! (androidMain), which the activity calls once with its application context. The JVM finds it only
//! because the activity also loads the library with `System.loadLibrary`.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use jni_sys::{JNI_OK, JNIEnv, JavaVM, jboolean, jclass, jobject};

static ONCE: Once = Once::new();
static SET: AtomicBool = AtomicBool::new(false);

/// `EngineAudio.attach(context)`: true when the context is set (now or earlier).
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loki_soundthere_EngineAudio_attach(env: *mut JNIEnv, _class: jclass, context: jobject) -> jboolean {
    if env.is_null() || context.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        ONCE.call_once(|| {
            // SAFETY: `env` is the JNIEnv the JVM passed to this native method, valid on this thread
            // for the length of the call, and `context` a live local reference it passed with it.
            // GetJavaVM and NewGlobalRef are JNI 1.1 functions, present in every Android runtime.
            unsafe {
                let interface = *env;
                if interface.is_null() {
                    return;
                }
                let mut vm: *mut JavaVM = std::ptr::null_mut();
                if ((*interface).v1_1.GetJavaVM)(env, &mut vm) != JNI_OK || vm.is_null() {
                    return;
                }
                // A global reference, never deleted: the application context lives as long as the
                // process, and so does this library.
                let global = ((*interface).v1_1.NewGlobalRef)(env, context);
                if global.is_null() {
                    return;
                }
                ndk_context::initialize_android_context(vm.cast::<c_void>(), global.cast::<c_void>());
            }
            SET.store(true, Ordering::Release);
        });
        SET.load(Ordering::Acquire)
    }))
    .unwrap_or(false)
}
