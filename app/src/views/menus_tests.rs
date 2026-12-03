//! The right-click menus, in process: a secondary press on each surface (the terminal, a space, an agent, a sub-agent, a tab, the Changes tab) opens
//! `opencode-ui`'s drawn menu with the rows it should have. On Linux and anywhere else rune has no pop-up menu, the old `tx.popup_menu` opened nothing at
//! all (a right-click on a space opened no menu): this is the regression test for that, and for the keys, Escape and focus.


thread_local! {
    /// The folder the window of this test keeps its files in; it lives as long as the test's thread.
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("menus-test");
}

