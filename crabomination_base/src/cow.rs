//! Copy-on-write box for snapshot-heavy state.

use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{Ordering, fence};

/// `&mut T` when `arc` is its allocation's only handle, without the
/// `lock cmpxchg` that `Arc::get_mut` / `Arc::make_mut` spend ruling out a
/// `Weak`. PERF `(-177)`.
///
/// ⚠ Sound only because the `Weak` case can't arise for the two `Arc`s this
/// serves: `CowBox`'s and `CardInstance::data` are private and nothing in the
/// workspace calls `Arc::downgrade`, so uniqueness is `strong == 1`. The
/// `Relaxed` read plus the `Acquire` fence synchronizes with the last other
/// handle's release-decrement in `Arc::drop`, as `make_mut`'s acquire does.
#[inline(always)]
pub fn unique_mut<T>(arc: &mut Arc<T>) -> Option<&mut T> {
    if Arc::strong_count(arc) != 1 {
        return None;
    }
    debug_assert_eq!(Arc::weak_count(arc), 0, "a Weak of a CoW Arc exists");
    fence(Ordering::Acquire);
    // SAFETY: `strong == 1` and no `Weak` exists (the invariant above), so
    // this `&mut Arc<T>` is the only path to the allocation for as long as
    // the returned borrow lives. `Arc::as_ptr` derives from the `Arc`'s own
    // `NonNull`, so the pointer carries write provenance.
    Some(unsafe { &mut *(Arc::as_ptr(arc) as *mut T) })
}

/// `Arc::make_mut` with [`unique_mut`]'s check on the common path: the check is
/// forced inline (a load, compare and branch) and the copy path is out of line,
/// so the common "unique" answer pays no call.
#[inline(always)]
pub fn make_mut<T: Clone>(arc: &mut Arc<T>) -> &mut T {
    if Arc::strong_count(arc) == 1 {
        debug_assert_eq!(Arc::weak_count(arc), 0, "a Weak of a CoW Arc exists");
        fence(Ordering::Acquire);
        // SAFETY: as in `unique_mut`.
        return unsafe { &mut *(Arc::as_ptr(arc) as *mut T) };
    }
    make_mut_slow(arc)
}

#[cold]
#[inline(never)]
fn make_mut_slow<T: Clone>(arc: &mut Arc<T>) -> &mut T {
    Arc::make_mut(arc)
}

/// What a [`CowBox`] does with its handle when it is dropped while
/// **unique**, and how it unshares. Every `CowBox` payload names one of these;
/// the default is plain `Arc` drop and `Arc::make_mut`, i.e. exactly the
/// behaviour before PERF `(-377)`. `Vec<U>` takes [`CowElem`]'s answer, which
/// is where the free list lives.
///
/// A trait on the payload rather than a `Drop` specialized to `CowBox<Vec<_>>`
/// because `Drop` can't be specialized, and per element rather than per `Vec`
/// because the orphan rule forbids `impl CowRelease for Vec<StackItem>` in the
/// engine crate.
pub trait CowRelease: Clone {
    /// `false` compiles every pool branch below out of this payload's paths.
    const POOLED: bool = false;
    /// Take `unique` (the box's only handle) off the box's hands.
    #[inline(always)]
    fn release(unique: Arc<Self>) {
        drop(unique);
    }
    /// A unique handle holding a copy of `src`, if the free list has a box to
    /// reuse. `None` falls back to `Arc::make_mut`.
    #[inline(always)]
    fn unshare_from(_src: &Self) -> Option<Arc<Self>> {
        None
    }
}

/// A `CowBox<Vec<Self>>` element's free list: [`cow_pool!`] gives a type one;
/// the default (`None`) keeps none.
pub type CowPool<T> = std::thread::LocalKey<std::cell::RefCell<Vec<Arc<Vec<T>>>>>;

/// A `CowBox<Vec<Self>>` element. The default keeps no pool; [`cow_pool!`]
/// gives a type a thread-local free list of emptied `Arc<Vec<Self>>` boxes.
pub trait CowElem: Clone + 'static {
    const POOLED: bool = false;
    /// The free list's depth.
    const POOL_CAP: usize = 0;
    /// This type's free list. One static per type, which is why it is a
    /// macro-generated method and not a `thread_local!` in a generic body.
    #[inline(always)]
    fn pool() -> Option<&'static CowPool<Self>> {
        None
    }
    /// Park an **emptied, unique** box, or free it when the list is full.
    #[inline]
    fn park(empty: Arc<Vec<Self>>) {
        let Some(pool) = Self::pool() else { return };
        // `try_with`: a zone dropped during thread teardown just frees.
        let _ = pool.try_with(|p| {
            if let Ok(mut p) = p.try_borrow_mut()
                && p.len() < Self::POOL_CAP
            {
                p.push(empty);
            }
        });
    }
    /// A parked box (unique and empty), if any.
    #[inline]
    fn take() -> Option<Arc<Vec<Self>>> {
        Self::pool()?.try_with(|p| p.try_borrow_mut().ok()?.pop()).ok().flatten()
    }
}

impl CowElem for u32 {}

impl<U: CowElem> CowRelease for Vec<U> {
    const POOLED: bool = U::POOLED;

    #[inline]
    fn release(mut unique: Arc<Vec<U>>) {
        if !U::POOLED {
            return drop(unique);
        }
        // Empty it here, so a parked box keeps no card alive and the elements
        // drop exactly when they did before.
        match unique_mut(&mut unique) {
            Some(v) => v.clear(),
            None => return drop(unique),
        }
        U::park(unique);
    }

    #[inline]
    fn unshare_from(src: &Vec<U>) -> Option<Arc<Vec<U>>> {
        if !U::POOLED {
            return None;
        }
        let mut a = U::take()?;
        let v = unique_mut(&mut a)?;
        v.extend_from_slice(src);
        Some(a)
    }
}

/// Give `$t` a thread-local free list of emptied `Arc<Vec<$t>>` boxes, at
/// most `$cap` deep: [`CowBox`] parks a zone's box when the zone dies unique
/// (a bot probe's unshared zones, mostly) and its unshares take one back,
/// saving the `Vec` buffer and the `Arc` box (PERF `(-377)`). One macro per
/// type because a `thread_local!` in a generic body is ONE static for every
/// instantiation.
///
/// Only unique handles are ever parked, and nothing clones a parked handle, so
/// a taken box is unique by construction. Parking the handle an unshare
/// *replaces* would be wrong: it is shared at that moment, and a pool
/// reference would make its other holder's next write unshare too.
#[macro_export]
macro_rules! cow_pool {
    ($t:ty, $cap:expr) => {
        impl $crate::cow::CowElem for $t {
            const POOLED: bool = true;
            const POOL_CAP: usize = $cap;
            #[inline(always)]
            fn pool() -> ::std::option::Option<&'static $crate::cow::CowPool<$t>> {
                ::std::thread_local! {
                    static POOL: ::std::cell::RefCell<
                        ::std::vec::Vec<::std::sync::Arc<::std::vec::Vec<$t>>>,
                    > = const { ::std::cell::RefCell::new(::std::vec::Vec::new()) };
                }
                ::std::option::Option::Some(&POOL)
            }
        }
    };
}

/// Copy-on-write box: `Clone` is an `Arc` bump, and the first `&mut` access
/// after a clone copies the inner value (`Arc::make_mut`); `Deref` / `DerefMut`
/// make it read like the plain type. Wraps the card zones in `GameState` and
/// `Player` and the rarely written groups (`PlayerCold`, `ColdState`), so a
/// state clone (bot probes, the `perform_action` checkpoint, undo snapshots)
/// costs reference bumps and a probe pays only for what its action mutates.
///
/// ⚠ Any `&mut` access, including a read-only `iter_mut`, copies the whole
/// inner value while a snapshot shares it — never worse than the eager clone
/// this replaced, but prefer `&self` on hot read paths. For card zones the cost
/// is small: [`CardInstance`](crate::card::CardInstance) is itself a CoW
/// handle, so unsharing a zone copies a vector of pointers.
///
/// The handle is `ManuallyDrop` only so `Drop` can hand a unique one to
/// [`CowRelease::release`] (the free list, PERF `(-377)`); a payload without a
/// pool drops it exactly as the derived glue did.
#[derive(Debug)]
pub struct CowBox<T: CowRelease>(ManuallyDrop<Arc<T>>);

impl<T: CowRelease> Drop for CowBox<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `drop` runs once and nothing reads `self.0` after it.
        let arc = unsafe { ManuallyDrop::take(&mut self.0) };
        if T::POOLED && Arc::strong_count(&arc) == 1 {
            T::release(arc);
        }
    }
}

impl<T: CowRelease> CowBox<T> {
    pub fn new(value: T) -> Self {
        Self(ManuallyDrop::new(Arc::new(value)))
    }

    /// Consume the box, returning the inner value (cloning only when a
    /// snapshot still shares it).
    pub fn into_inner(self) -> T {
        let mut me = ManuallyDrop::new(self);
        // SAFETY: `me` is never dropped, so the handle is moved out once.
        let arc = unsafe { ManuallyDrop::take(&mut me.0) };
        Arc::try_unwrap(arc).unwrap_or_else(|arc| (*arc).clone())
    }

    /// The unshare, out of line: a pooled payload copies into a parked box
    /// (PERF `(-377)`), anything else is `Arc::make_mut`'s copy.
    #[cold]
    #[inline(never)]
    fn unshare(&mut self) -> &mut T {
        if T::POOLED
            && let Some(fresh) = T::unshare_from(&self.0)
        {
            *self.0 = fresh;
        }
        Arc::make_mut(&mut self.0)
    }

    /// True when both handles still share one allocation — i.e. neither has
    /// been written since the clone. Test-only observability for the CoW
    /// contract; the engine never branches on it.
    pub fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Appending, the one write shape that isn't a general `DerefMut`.
/// `Arc::make_mut` materializes with `Vec::clone`, which returns `capacity ==
/// len`, so the push after the first write following a state clone always
/// reallocated. Materializing with room removes that. Inherent, so it shadows
/// the `Deref`'d `Vec::push` at every call site — the same device as
/// `layers::Printed<Vec<_>>::push`.
impl<T: CowElem> CowBox<Vec<T>> {
    #[inline]
    pub fn push(&mut self, value: T) {
        if let Some(v) = unique_mut(&mut self.0) {
            v.push(value);
            return;
        }
        // `next_power_of_two`, not `len + 1`: at exactly the new length the
        // next push on the now-unique box reallocates again. The headroom is at
        // most 2x of a buffer already being copied. PERF `(-370)`.
        let want = (self.0.len() + 1).next_power_of_two();
        // A parked box (PERF `(-377)`): both allocations below come back.
        if T::POOLED
            && let Some(mut fresh) = T::take()
            && let Some(v) = unique_mut(&mut fresh)
        {
            v.reserve(want);
            v.extend_from_slice(&self.0);
            v.push(value);
            *self.0 = fresh;
            return;
        }
        let mut v = Vec::with_capacity(want);
        v.extend_from_slice(&self.0);
        v.push(value);
        *self.0 = Arc::new(v);
    }
}

impl<T: CowRelease> Clone for CowBox<T> {
    fn clone(&self) -> Self {
        Self(ManuallyDrop::new(Arc::clone(&self.0)))
    }
}

impl<T: CowRelease + Default> Default for CowBox<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: CowRelease> Deref for CowBox<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: CowRelease> DerefMut for CowBox<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        if Arc::strong_count(&self.0) == 1 {
            debug_assert_eq!(Arc::weak_count(&self.0), 0, "a Weak of a CoW Arc exists");
            fence(Ordering::Acquire);
            // SAFETY: as in `unique_mut`.
            return unsafe { &mut *(Arc::as_ptr(&self.0) as *mut T) };
        }
        self.unshare()
    }
}

impl<T: CowRelease> From<T> for CowBox<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: CowRelease + PartialEq> PartialEq for CowBox<T> {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl<T: CowRelease + Eq> Eq for CowBox<T> {}

// `for x in &zone` / `for x in &mut zone` — deref coercion doesn't apply
// to `for` loops, so forward IntoIterator explicitly.
impl<'a, T: CowRelease> IntoIterator for &'a CowBox<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        (&*self.0).into_iter()
    }
}

impl<'a, T: CowRelease> IntoIterator for &'a mut CowBox<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        (&mut **self).into_iter()
    }
}

impl<T: CowRelease + serde::Serialize> serde::Serialize for CowBox<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: CowRelease + serde::Deserialize<'de>> serde::Deserialize<'de> for CowBox<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clone_shares_until_written() {
        let mut a: CowBox<Vec<u32>> = vec![1, 2, 3].into();
        let b = a.clone();
        assert!(a.shares_with(&b), "clone shares the allocation");
        a.push(4);
        assert!(!a.shares_with(&b), "first write unshares");
        assert_eq!(*a, vec![1, 2, 3, 4]);
        assert_eq!(*b, vec![1, 2, 3], "the snapshot kept the old value");
    }

    /// PERF `(-177)`: the fast path answers by `strong == 1` alone, so it
    /// must say "shared" while a clone lives and "unique" the moment it is
    /// dropped — and never unshare on its own.
    #[test]
    fn unique_mut_tracks_the_strong_count() {
        let mut a: CowBox<Vec<u32>> = vec![1].into();
        let b = a.clone();
        assert!(unique_mut(&mut a.0).is_none(), "shared while the clone lives");
        assert!(a.shares_with(&b), "a refused check does not unshare");
        drop(b);
        let v = unique_mut(&mut a.0).expect("unique once the clone is gone");
        v.push(2);
        assert_eq!(*a, vec![1, 2]);
        let c = a.clone();
        *a = vec![9];
        assert_eq!(*c, vec![1, 2], "make_mut's copy path still copies");
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Pooled(u32);
    crate::cow_pool!(Pooled, 2);

    /// PERF `(-377)`: a zone dropped unique parks its box, emptied, and the
    /// next unshare (a `push` or a `DerefMut`) reuses that box; a zone dropped
    /// while a snapshot shares it parks nothing.
    #[test]
    fn a_unique_drop_parks_its_box_and_an_unshare_reuses_it() {
        let dead: CowBox<Vec<Pooled>> = vec![Pooled(7)].into();
        let parked_at = Arc::as_ptr(&dead.0);
        drop(dead);
        let mut a: CowBox<Vec<Pooled>> = vec![Pooled(1)].into();
        let b = a.clone();
        a.push(Pooled(2));
        assert_eq!(Arc::as_ptr(&a.0), parked_at, "the push unshare took the parked box");
        assert_eq!(*a, vec![Pooled(1), Pooled(2)]);
        assert_eq!(*b, vec![Pooled(1)], "the snapshot kept the old value");

        let shared = b.clone();
        drop(b); // still shared with `shared`: must not be parked
        assert!(<Pooled as CowElem>::take().is_none(), "a shared drop parks nothing");
        drop(a); // unique: parked, emptied
        let mut c = shared.clone();
        c.retain(|_| true); // a `DerefMut` unshare
        assert_eq!(Arc::as_ptr(&c.0), parked_at, "the DerefMut unshare took it too");
        assert_eq!(*c, vec![Pooled(1)]);
    }
}
