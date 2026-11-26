//! Long-lived services shared by every screen, ported from the Android app's repositories and
//! playback service. Each runs its slow work off the UI thread and exposes plain state the
//! screens' models read each frame.
