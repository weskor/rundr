//! Work that goes to a thread of its own and comes back to the window's thread: what a feature's host hands it ([`Spawn`]) and what the thread gives back ([`Post`]).

use rune::Tx;
use std::sync::Arc;

/// What a thread hands back: it runs on the UI thread, with the window as the feature knows it (`H`, a feature's host trait object).
pub type Then<H> = Box<dyn FnOnce(&mut H, &mut Tx) + Send>;

/// Hands `Then` to the window's thread, from any thread; a clone goes where the work goes.
pub type Post<H> = Arc<dyn Fn(Then<H>) + Send + Sync>;

/// Work for a thread of its own, named: it is given the way back.
pub type Work<H> = Box<dyn FnOnce(Post<H>) + Send>;

/// What a thread hands back that may find nothing new: it lands, and says whether it changed anything the window draws (a look that finds nothing asks for no frame).
pub type Probe<H> = Box<dyn FnOnce(&mut H, &mut Tx) -> bool + Send>;

/// Hands a [`Probe`] to the window's thread, from any thread.
pub type PostIf<H> = Arc<dyn Fn(Probe<H>) + Send + Sync>;

/// Work for a thread of its own, named: it is given the way back for a [`Probe`].
pub type WorkIf<H> = Box<dyn FnOnce(PostIf<H>) + Send>;
