//! A clock that moves when told to: both readings together.

use rundr_kernel::clock::Clock;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Default)]
pub struct Fake {
    wall: Rc<Cell<i64>>,
    mono: Rc<Cell<u64>>,
}

impl Fake {
    pub fn at(wall_ms: i64) -> Fake {
        let f = Fake::default();
        f.wall.set(wall_ms);
        f
    }
}

impl Clock for Fake {
    fn wall_ms(&self) -> i64 {
        self.wall.get()
    }

    fn mono_ms(&self) -> u64 {
        self.mono.get()
    }
}
