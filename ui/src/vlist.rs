//! A virtual `IObservableVector<IInspectable>` for list items. XAML asks for items only as
//! they scroll into view, so a list of a million events costs nothing until it is shown:
//! `GetAt` builds (or reuses) the bound row for that position on demand.

use std::sync::atomic::{AtomicU32, Ordering};

use windows_collections::{
    CollectionChange, IIterable, IIterable_Impl, IIterator, IIterator_Impl, IObservableVector, IObservableVector_Impl, IVector,
    IVector_Impl, IVectorChangedEventArgs, IVectorChangedEventArgs_Impl, IVectorView, VectorChangedEventHandler,
};
use windows_core::{ComObject, Error, Event, IInspectable, IUnknownImpl, Ref, Result, implement};

const E_BOUNDS: windows_core::HRESULT = windows_core::HRESULT(0x8000000Bu32 as i32);
const E_NOTIMPL: windows_core::HRESULT = windows_core::HRESULT(0x80004001u32 as i32);

type GetFn = Box<dyn Fn(u32) -> Option<IInspectable> + Send + Sync>;
type IndexFn = Box<dyn Fn(&IInspectable) -> Option<u32> + Send + Sync>;

#[implement(IObservableVector<IInspectable>, IVector<IInspectable>, IIterable<IInspectable>)]
pub struct VirtualList {
    len: AtomicU32,
    get: GetFn,
    index_of: IndexFn,
    handlers: Event<VectorChangedEventHandler<IInspectable>>,
}

/// The list and the interface XAML binds to.
pub struct Virtual {
    obj: ComObject<VirtualList>,
    pub source: IObservableVector<IInspectable>,
}

impl Virtual {
    /// `get(i)` returns the item at position i; `index_of` maps an item back to its position.
    pub fn new(
        get: impl Fn(u32) -> Option<IInspectable> + Send + Sync + 'static,
        index_of: impl Fn(&IInspectable) -> Option<u32> + Send + Sync + 'static,
    ) -> Virtual {
        let obj = ComObject::new(VirtualList {
            len: AtomicU32::new(0),
            get: Box::new(get),
            index_of: Box::new(index_of),
            handlers: Event::new(),
        });
        let source: IObservableVector<IInspectable> = obj.to_interface();
        Virtual { obj, source }
    }

    pub fn len(&self) -> u32 {
        self.obj.len.load(Ordering::Relaxed)
    }

    /// Everything changed (new contents, new order).
    pub fn reset(&self, len: usize) {
        self.obj.len.store(len as u32, Ordering::Relaxed);
        self.fire(CollectionChange::Reset, 0);
    }

    /// One item was inserted at `index`; the list is now `len` long.
    pub fn inserted(&self, index: usize, len: usize) {
        self.obj.len.store(len as u32, Ordering::Relaxed);
        self.fire(CollectionChange::ItemInserted, index as u32);
    }

    fn fire(&self, change: CollectionChange, index: u32) {
        let args: IVectorChangedEventArgs = ComObject::new(ChangedArgs { change, index }).into_interface();
        let source = self.source.clone();
        self.obj.handlers.call(|h| h.Invoke(&source, &args));
    }
}

#[implement(IVectorChangedEventArgs)]
struct ChangedArgs {
    change: CollectionChange,
    index: u32,
}

impl IVectorChangedEventArgs_Impl for ChangedArgs_Impl {
    fn CollectionChange(&self) -> Result<CollectionChange> {
        Ok(self.change)
    }
    fn Index(&self) -> Result<u32> {
        Ok(self.index)
    }
}

impl IObservableVector_Impl<IInspectable> for VirtualList_Impl {
    fn VectorChanged(&self, handler: Ref<VectorChangedEventHandler<IInspectable>>) -> Result<i64> {
        self.handlers.add(handler.ok()?)
    }
    fn RemoveVectorChanged(&self, token: i64) -> Result<()> {
        self.handlers.remove(token);
        Ok(())
    }
}

impl IVector_Impl<IInspectable> for VirtualList_Impl {
    fn GetAt(&self, index: u32) -> Result<IInspectable> {
        if index >= self.len.load(Ordering::Relaxed) {
            return Err(Error::from(E_BOUNDS));
        }
        (self.get)(index).ok_or_else(|| Error::from(E_BOUNDS))
    }
    fn Size(&self) -> Result<u32> {
        Ok(self.len.load(Ordering::Relaxed))
    }
    fn GetView(&self) -> Result<IVectorView<IInspectable>> {
        Err(Error::from(E_NOTIMPL))
    }
    fn IndexOf(&self, value: Ref<IInspectable>, index: &mut u32) -> Result<bool> {
        match value.as_ref().and_then(|v| (self.index_of)(v)) {
            Some(i) => {
                *index = i;
                Ok(true)
            }
            None => {
                *index = 0;
                Ok(false)
            }
        }
    }
    fn SetAt(&self, _: u32, _: Ref<IInspectable>) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn InsertAt(&self, _: u32, _: Ref<IInspectable>) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn RemoveAt(&self, _: u32) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn Append(&self, _: Ref<IInspectable>) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn RemoveAtEnd(&self) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn Clear(&self) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
    fn GetMany(&self, start: u32, items: &mut [Option<IInspectable>]) -> Result<u32> {
        let len = self.len.load(Ordering::Relaxed);
        let mut n = 0;
        for (slot, i) in items.iter_mut().zip(start..len) {
            *slot = (self.get)(i);
            n += 1;
        }
        Ok(n)
    }
    fn ReplaceAll(&self, _: &[Option<IInspectable>]) -> Result<()> {
        Err(Error::from(E_NOTIMPL))
    }
}

impl IIterable_Impl<IInspectable> for VirtualList_Impl {
    fn First(&self) -> Result<IIterator<IInspectable>> {
        let owner: IVector<IInspectable> = self.to_object().into_interface();
        Ok(ComObject::new(Iter { owner, pos: AtomicU32::new(0) }).into_interface())
    }
}

#[implement(IIterator<IInspectable>)]
struct Iter {
    owner: IVector<IInspectable>,
    pos: AtomicU32,
}

impl IIterator_Impl<IInspectable> for Iter_Impl {
    fn Current(&self) -> Result<IInspectable> {
        self.owner.GetAt(self.pos.load(Ordering::Relaxed))
    }
    fn HasCurrent(&self) -> Result<bool> {
        Ok(self.pos.load(Ordering::Relaxed) < self.owner.Size()?)
    }
    fn MoveNext(&self) -> Result<bool> {
        let p = self.pos.fetch_add(1, Ordering::Relaxed) + 1;
        Ok(p < self.owner.Size()?)
    }
    fn GetMany(&self, items: &mut [Option<IInspectable>]) -> Result<u32> {
        let start = self.pos.load(Ordering::Relaxed);
        let size = self.owner.Size()?;
        let mut n = 0;
        for (slot, i) in items.iter_mut().zip(start..size) {
            *slot = self.owner.GetAt(i).ok();
            n += 1;
        }
        self.pos.store(start + n, Ordering::Relaxed);
        Ok(n)
    }
}
