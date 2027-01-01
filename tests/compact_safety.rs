// SPDX-License-Identifier: AGPL-3.0-only
// Regression tests for the stable-Rust compact storage port.
extern crate cb_simulation;
use cb_simulation::compact::{Compact, CVec, CHashMap};
use std::mem::{ManuallyDrop, size_of};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn empty_and_trivial_vec_operations() {
    let mut items: CVec<u128> = CVec::new();
    assert!(items.as_ref().is_empty());
    items.extend_from_copy_slice(&[1, 2, 3, 4, 5]);
    assert_eq!(items.pop(), Some(5));
    items.retain(|v| *v % 2 == 0);
    assert_eq!(&items[..], &[2,4]);
    assert_eq!(items.swap_remove(1),4);
    items.truncate(0);
    assert!(items.is_empty());
}
#[test]
fn nested_vec_compacts_and_reopens_values() {
    let inner: CVec<u64> = vec![2,4,8].into_iter().collect();
    let outer: CVec<CVec<u64>> = vec![inner, vec![16,32].into_iter().collect()].into_iter().collect();
    let mut source=ManuallyDrop::new(outer);
    let bytes=source.total_size_bytes();
    let mut backing=vec![0u128; (bytes+size_of::<u128>()-1)/size_of::<u128>()];
    let dest=backing.as_mut_ptr() as *mut CVec<CVec<u64>>;
    unsafe {
        Compact::compact_behind(&mut *source,dest);
        assert!((*dest).is_still_compact());
        assert_eq!(&(&*dest).get(0).unwrap()[..], &[2,4,8]);
        assert_eq!(&(&*dest).get(1).unwrap()[..], &[16,32]);
        let free=Compact::decompact(dest);
        assert_eq!(&free[1][..], &[16,32]);
        std::ptr::drop_in_place(dest);
    }
}
#[test]
fn nested_map_preserves_values_through_clone_and_compact() {
    let mut map: CHashMap<u32,CVec<u64>>=CHashMap::new();
    map.insert(7,vec![1,3,5].into_iter().collect());
    map.insert(9,vec![2,4,6].into_iter().collect());
    let mut source=ManuallyDrop::new(map.clone());
    let bytes=source.total_size_bytes();
    let mut backing=vec![0u128; (bytes+15)/16];
    let dest=backing.as_mut_ptr() as *mut CHashMap<u32,CVec<u64>>;
    unsafe {
        Compact::compact_behind(&mut *source,dest);
        assert_eq!(&(*dest).get(7).unwrap()[..], &[1,3,5]);
        assert_eq!(&(*dest).get(9).unwrap()[..], &[2,4,6]);
        let free=Compact::decompact(dest);
        assert_eq!(&free.get(9).unwrap()[..], &[2,4,6]);
        std::ptr::drop_in_place(dest);
    }
}
static DROPS: AtomicUsize = AtomicUsize::new(0);
#[derive(Clone)]
struct Droppable(u32);
impl Drop for Droppable { fn drop(&mut self) { DROPS.fetch_add(1,Ordering::SeqCst); } }
impl Compact for Droppable {
    fn is_still_compact(&self)->bool {true}
    fn dynamic_size_bytes(&self)->usize {0}
    unsafe fn compact(source:*mut Self,dest:*mut Self,_:*mut u8){std::ptr::write(dest,std::ptr::read(source));}
    unsafe fn decompact(source:*const Self)->Self {std::ptr::read(source)}
}
#[test]
fn partial_into_iter_drops_only_remaining_values() {
    DROPS.store(0,Ordering::SeqCst);
    let items: CVec<Droppable>=vec![Droppable(1),Droppable(2),Droppable(3)].into_iter().collect();
    let mut iter=items.into_iter(); let first=iter.next().unwrap(); assert_eq!(first.0,1);
    drop(first); drop(iter);
    assert_eq!(DROPS.load(Ordering::SeqCst),3);
}
