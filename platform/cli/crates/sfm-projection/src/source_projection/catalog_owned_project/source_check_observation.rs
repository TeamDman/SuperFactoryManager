use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

type Observer = Box<dyn FnMut(&'static str)>;
thread_local! {
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
}

pub struct Scope(PhantomData<Rc<()>>);

///
/// # Panics
/// Panics when a source-check observer is already installed on this thread.
pub fn install(observer: impl FnMut(&'static str) + 'static) -> Scope {
    OBSERVER.with(|slot| {
        assert!(slot.borrow().is_none());
        *slot.borrow_mut() = Some(Box::new(observer));
    });
    Scope(PhantomData)
}

pub(super) fn notify(check: &'static str) {
    OBSERVER.with(|slot| {
        if let Some(observer) = slot.borrow_mut().as_mut() {
            observer(check);
        }
    });
}

impl Drop for Scope {
    fn drop(&mut self) {
        OBSERVER.with(|slot| {
            slot.borrow_mut().take();
        });
    }
}
