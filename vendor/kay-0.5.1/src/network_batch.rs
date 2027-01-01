//! Length-prefixed outgoing batches. The configured batch size is a target,
//! not a maximum individual packet. Preserve the existing little-endian u32
//! framing and allow a bounded dedicated frame for a larger legitimate packet.
pub(crate) const MAX_FRAME_BYTES:usize=32*1024*1024;
pub(crate) const MAX_PENDING_BYTES:usize=64*1024*1024;
const PREFIX:usize=4;
const MIN_TARGET:usize=10; // framed turn marker: u16 + u32 + length

#[derive(Copy,Clone,Debug,Eq,PartialEq)]
pub(crate) enum BatchLimit { FrameTooLarge, PendingCapacity, Allocation }

pub(crate) fn batch_target(requested:usize)->usize {
    requested.max(MIN_TARGET).min(MAX_FRAME_BYTES)
}
pub(crate) fn enqueue_batch(out:&mut Vec<Vec<u8>>, target:usize, size:usize)->Result<&mut Vec<u8>,BatchLimit>{
    enqueue_with_limits(out,batch_target(target),size,MAX_FRAME_BYTES,MAX_PENDING_BYTES)
}
fn enqueue_with_limits(out:&mut Vec<Vec<u8>>,target:usize,size:usize,max_frame:usize,max_pending:usize)->Result<&mut Vec<u8>,BatchLimit>{
    let framed=size.checked_add(PREFIX).ok_or(BatchLimit::FrameTooLarge)?;
    if framed>max_frame || size>u32::MAX as usize {return Err(BatchLimit::FrameTooLarge);}
    let allocated=out.iter().fold(0usize,|sum,b|sum.saturating_add(b.capacity()));
    let last=out.last();
    let used=last.map_or(0,|b|b.len());
    let reuse=last.is_some() && (used==0 || (framed<=target && used.checked_add(framed).map_or(false,|n|n<=target)));
    let old_cap=if reuse {last.unwrap().capacity()} else {0};
    let needed=if reuse {used.checked_add(framed).ok_or(BatchLimit::FrameTooLarge)?}else{framed};
    let desired=old_cap.max(target.max(needed));
    if desired>max_frame || allocated.saturating_sub(old_cap).saturating_add(desired)>max_pending {return Err(BatchLimit::PendingCapacity);}
    if !reuse {out.push(Vec::new());}
    let batch=out.last_mut().expect("batch created");
    if batch.capacity()<desired {
        // Reserve exact needed capacity before serialization; if allocation
        // fails the connection is rejected without adding any partial packet.
        batch.try_reserve_exact(desired-batch.len()).map_err(|_|BatchLimit::Allocation)?;
    }
    if allocated.saturating_sub(old_cap).saturating_add(batch.capacity())>max_pending {
        return Err(BatchLimit::PendingCapacity);
    }
    batch.extend_from_slice(&(size as u32).to_le_bytes());
    Ok(batch)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn push(out:&mut Vec<Vec<u8>>,target:usize,payload:&[u8]){
        enqueue_with_limits(out,target,payload.len(),256,512).unwrap().extend_from_slice(payload);
    }
    fn decode(batches:&[Vec<u8>])->Vec<Vec<u8>> {
        let mut messages=Vec::new();
        for b in batches {
            let mut cursor=0;
            while cursor<b.len(){
                let n=u32::from_le_bytes([b[cursor],b[cursor+1],b[cursor+2],b[cursor+3]]) as usize;
                cursor+=4;messages.push(b[cursor..cursor+n].to_vec());cursor+=n;
            }
        }
        messages
    }
    #[test]fn normal_exact_boundary_then_oversize_standalone_then_normal_preserves_bytes_and_order(){
        let mut b=vec![Vec::new()];
        let a=vec![1,2,3];let c=vec![4,5,6,7,8];let big=(0..60).collect::<Vec<u8>>();let d=vec![9,10];
        push(&mut b,16,&a);push(&mut b,16,&c);assert_eq!(b.len(),1);assert_eq!(b[0].len(),16);
        push(&mut b,16,&big);assert_eq!(b[1].len(),64);
        push(&mut b,16,&d);assert_eq!(b[2].len(),6);
        assert_eq!(decode(&b),vec![a,c,big,d]);
    }
    #[test]fn empty_existing_batch_accepts_dedicated_frame_without_empty_prefix_or_overruns(){
        let mut b=vec![Vec::new()];let p=vec![42u8;100];
        push(&mut b,16,&p);assert_eq!(b.len(),1);assert_eq!(decode(&b),vec![p]);
        assert_eq!(b[0].len(),104);
    }
    #[test]fn over_frame_limit_and_over_queue_limit_rejected_without_partial_message(){
        let mut b=vec![Vec::new()];
        assert_eq!(enqueue_with_limits(&mut b,16,usize::MAX,256,512),Err(BatchLimit::FrameTooLarge));
        assert_eq!(enqueue_with_limits(&mut b,16,253,256,512),Err(BatchLimit::FrameTooLarge));
        enqueue_with_limits(&mut b,16,20,256,40).unwrap().extend_from_slice(&[7;20]);
        let original=b.clone();
        assert_eq!(enqueue_with_limits(&mut b,16,20,256,40),Err(BatchLimit::PendingCapacity));
        assert_eq!(b,original);assert_eq!(decode(&b),vec![vec![7;20]]);
        let mut production=vec![Vec::new()];
        assert_eq!(enqueue_batch(&mut production,500_000,MAX_FRAME_BYTES),Err(BatchLimit::FrameTooLarge));
        assert!(production[0].is_empty());
    }
    #[test]fn actual_500kb_target_accepts_larger_unchanged_wire_frame(){
        let mut b=vec![Vec::new()];let payload=(0..750_000).map(|i|(i%251) as u8).collect::<Vec<_>>();
        enqueue_batch(&mut b,500_000,payload.len()).unwrap().extend_from_slice(&payload);
        enqueue_batch(&mut b,500_000,6).unwrap().extend_from_slice(&[0;6]);
        assert_eq!(b[0].len(),750_004);assert_eq!(b[1].len(),10);
        assert_eq!(decode(&b),vec![payload,vec![0;6]]);
    }
}
