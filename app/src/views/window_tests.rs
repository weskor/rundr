//! The window's layout, in process: a scene's state drawn by rune's runtime at a window size, with the window's
//! own controls as macOS reports them (`ChromeInsets`: the traffic lights at the leading edge, the band's height),
//! read back as rects, and pressed and dragged at points. No GPU and no core.


thread_local! {
    /// The folder the windows of this test keep their files in. Windows write to it after `window` returns (what `Rundr` saves as it goes), so
    /// the guard lives as long as the test's thread, which is the test.
    static HOME: rundr_testkit::tmp::Tmp = rundr_testkit::tmp::Tmp::new("window-test");
}

