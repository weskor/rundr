//! A picture pasted into a terminal on this computer. A program is typed at, and a picture is not text: it goes to a file in rundr's own folder (`rundr_term::pasted`, on a thread of its own) and the
//! file's path is pasted, as the path of a file dropped on the terminal is (an agent reads a picture that way).

use std::path::PathBuf;
use std::time::SystemTime;

use rundr_kernel::host::ShellHost;
use rundr_ui::window::Effects;
use rune::Tx;
use rune::clipboard::ClipboardImage;

use crate::{SafetyHost, paste_text, quote_paths};

/// Where pasted pictures are kept: `pasted` in rundr's folder.
pub fn folder() -> PathBuf {
    rundr_settings::home_dir().join("pasted")
}

/// The clipboard's picture for the program in terminal `key`, on this computer: written on a thread of its own, then its path goes in as a paste (the paste rule sees it, as it sees a dropped file's).
/// A pane with no terminal (it is still starting, or its terminal ended) gets no file: the person is told.
pub fn paste_image<H: SafetyHost + Effects + ShellHost>(host: &mut H, key: &str, image: ClipboardImage) {
    if host.term(key).is_none() {
        return host.toast("Image not pasted", "This pane has no terminal to paste into yet.", false);
    }
    let (dir, key) = (folder(), key.to_owned());
    host.spawn(
        "rundr-paste-image",
        Box::new(move |post| {
            let kept = rundr_term::pasted::keep(&dir, image.png(), SystemTime::now());
            post(Box::new(move |h: &mut H, _tx: &mut Tx| match kept {
                Ok(path) => paste_text(h, &key, &quote_paths([path.to_string_lossy().into_owned()])),
                Err(e) => h.toast("Image not pasted", &format!("It could not be written to {}: {e}", dir.display()), true),
            }));
        }),
    );
}
