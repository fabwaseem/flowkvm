//! Manual check: lock state is read correctly from a background thread (like the injector and
//! hook threads) right after it changes. Briefly toggles Scroll Lock and restores it.
#[cfg(windows)]
fn main() {
    use flowkvm_input_windows::{lock_state, Injector};
    use flowkvm_protocol::keys::lock;
    let t = std::thread::spawn(|| {
        let mut inj = Injector::new();
        let before = lock_state();
        let toggled = inj.sync_locks(before ^ lock::SCROLL);
        std::thread::sleep(std::time::Duration::from_millis(150));
        let same_thread = lock_state();
        let other_thread = std::thread::spawn(lock_state).join().unwrap();
        inj.sync_locks(before);
        std::thread::sleep(std::time::Duration::from_millis(150));
        let restored = lock_state();
        println!("before={before:03b} toggled={toggled:03b} after(same thread)={same_thread:03b} after(new thread)={other_thread:03b} restored={restored:03b}");
        assert_eq!(
            same_thread,
            before ^ lock::SCROLL,
            "same thread sees the change"
        );
        assert_eq!(
            other_thread,
            before ^ lock::SCROLL,
            "fresh thread sees the change"
        );
        assert_eq!(restored, before);
    });
    t.join().unwrap();
    println!("ok");
}
#[cfg(not(windows))]
fn main() {}
