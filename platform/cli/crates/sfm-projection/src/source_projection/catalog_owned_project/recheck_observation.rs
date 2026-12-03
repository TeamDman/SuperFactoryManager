use super::CatalogOwnedProject;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

type Observer = Box<dyn FnMut(&CatalogOwnedProject)>;
thread_local! {
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
}

pub struct Scope {
    _same_thread: PhantomData<Rc<()>>,
}

///
/// # Panics
/// Panics when a recheck observer is already installed on this thread.
pub fn install(observer: impl FnMut(&CatalogOwnedProject) + 'static) -> Scope {
    OBSERVER.with(|slot| {
        let mut slot = slot.borrow_mut();
        assert!(slot.is_none(), "test recheck observer already installed");
        *slot = Some(Box::new(observer));
    });
    Scope {
        _same_thread: PhantomData,
    }
}

pub(super) fn notify(project: &CatalogOwnedProject) {
    OBSERVER.with(|slot| {
        if let Some(observer) = slot.borrow_mut().as_mut() {
            observer(project);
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
