//! Serialize panel creation across nested Windows messages and IPC threads.

use std::sync::Mutex;

enum State<T> {
    Idle,
    Opening(Option<T>),
}

pub struct Requests<T>(Mutex<State<T>>);

impl<T> Default for Requests<T> {
    fn default() -> Self {
        Self(Mutex::new(State::Idle))
    }
}

impl<T: PartialEq> Requests<T> {
    // Building WebView2 pumps messages. Never wait for the first WebView in
    // its own nested message loop, and never hold a lock across UI calls.
    pub fn run(
        &self,
        mut request: T,
        mut show: impl FnMut(&T) -> Result<(), String>,
    ) -> Result<(), String> {
        let lock = || self.0.lock().map_err(|_| "Panel unavailable".to_owned());
        {
            let mut state = lock()?;
            if let State::Opening(pending) = &mut *state {
                *pending = Some(request);
                return Ok(());
            }
            *state = State::Opening(None);
        }
        loop {
            let result = show(&request);
            let mut state = lock()?;
            if let State::Opening(pending) = &mut *state
                && let Some(next) = pending.take()
                && next != request
                && result.is_ok()
            {
                request = next;
                continue;
            }
            *state = State::Idle;
            return result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn double_click_cannot_build_a_second_window() {
        let queue = Requests::default();
        let visited = RefCell::new(Vec::new());
        queue
            .run(1, |key| {
                visited.borrow_mut().push(*key);
                if *key == 1 {
                    queue.run(1, |_| panic!("reentrant construction"))?;
                    queue.run(2, |_| panic!("reentrant construction"))?;
                    queue.run(3, |_| panic!("reentrant construction"))?;
                }
                Ok(())
            })
            .expect("complete");
        assert_eq!(*visited.borrow(), [1, 3]);
    }

    #[test]
    fn failure_releases_the_next_open() {
        let queue = Requests::default();
        assert_eq!(queue.run(8, |_| Err("closed".into())), Err("closed".into()));
        let mut opened = false;
        queue
            .run(8, |_| {
                opened = true;
                Ok(())
            })
            .expect("reopen");
        assert!(opened);
    }

    #[test]
    fn repeated_identical_request_is_coalesced() {
        let queue = Requests::default();
        let mut visits = 0;
        queue
            .run(9, |_| {
                visits += 1;
                assert_eq!(visits, 1);
                queue.run(9, |_| unreachable!())
            })
            .expect("coalesced");
        assert_eq!(visits, 1);
    }
}
