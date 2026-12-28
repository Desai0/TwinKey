use crate::config::Sound;

#[cfg(windows)]
pub fn play(sound: Sound) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
    use windows::core::w;
    let alias = match sound {
        Sound::Silent => return,
        Sound::Click => w!("SystemDefault"),
        Sound::Bell => w!("SystemAsterisk"),
        Sound::Alert => w!("SystemExclamation"),
    };
    // These are static, nul-terminated system aliases, valid across asynchronous playback.
    unsafe {
        let _ = PlaySoundW(alias, None, SND_ASYNC | SND_ALIAS | SND_NODEFAULT);
    }
}

#[cfg(target_os = "macos")]
pub fn play(sound: Sound) {
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSString;
    let name = match sound {
        Sound::Silent => return,
        Sound::Click => "Pop",
        Sound::Bell => "Glass",
        Sound::Alert => "Basso",
    };
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(sound) = NSSound::soundNamed(&NSString::from_str(name)) {
            sound.play();
        }
    });
}
