//! `KVM_CREATE_VM` result: one virtual machine.

use alloc::sync::Arc;
use alloc::borrow::Cow;
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::file::FileLike;
use crate::sync::Mutex;
use crate::mm::SharedMapping;
use crate::task::UserTaskRef;
use crate::StarryResult;
use ax_io::SeekFrom;
use crate::file::{IoDst, IoSrc};
use axfs_ng_vfs::VfsError;
use axpoll::{IoEvents, Pollable};

use super::{copy_in, uapi};

/// One guest memory slot (`KVM_SET_USER_MEMORY_REGION`). Step 1: slot 0 only,
/// one page at GPA 0, which is exactly what `kvm-hello.c` sets up.
pub(crate) struct GuestSlot {
    pub(crate) guest_phys_addr: u64,
    pub(crate) memory_size: u64,
    /// Guest GPA -> host user bytes. Step 1 keeps a single copied page; the
    /// SVM path will swap this for a pinned mapping.
    pub(crate) page: alloc::vec::Vec<u8>,
}

/// A KVM virtual machine (the fd returned by `KVM_CREATE_VM`).
pub(crate) struct KvmVm {
    next_vcpu_id: AtomicUsize,
    slot: Mutex<Option<GuestSlot>>,
}

impl KvmVm {
    pub(crate) fn new() -> Self {
        Self {
            next_vcpu_id: AtomicUsize::new(0),
            slot: Mutex::new(None),
        }
    }

    pub(crate) fn slot_page(&self) -> Option<alloc::vec::Vec<u8>> {
        self.slot.lock().as_ref().map(|s| s.page.clone())
    }

    fn set_user_memory_region(&self, current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        let region: uapi::KvmUserspaceMemoryRegion = copy_in(current, arg)?;
        if region.slot != 0 || region.flags != 0 {
            // Step 1: exactly one writable slot at index 0.
            return Err(VfsError::InvalidInput.into());
        }
        if region.memory_size == 0 || region.memory_size > 0x1000 {
            return Err(VfsError::InvalidInput.into());
        }
        if region.guest_phys_addr != 0 {
            return Err(VfsError::InvalidInput.into());
        }
        // Copy the guest image in now; kvm-hello writes the 5 bytes before
        // KVM_RUN and never touches the mapping again.
        let src = crate::mm::UserConstPtr::<u8>::from(region.userspace_addr as usize);
        let page = src
            .read_slice(current, region.memory_size as usize)
            .map_err(|_| VfsError::InvalidData)?;
        *self.slot.lock() = Some(GuestSlot {
            guest_phys_addr: region.guest_phys_addr,
            memory_size: region.memory_size,
            page,
        });
        Ok(0)
    }

    fn create_vcpu(&self, _current: &UserTaskRef, arg: usize) -> StarryResult<usize> {
        if self.slot.lock().is_none() {
            // kvm-hello maps memory before creating the vcpu; require it so
            // the vcpu always has a guest image to run.
            return Err(VfsError::InvalidInput.into());
        }
        let id = self.next_vcpu_id.fetch_add(1, Ordering::Relaxed);
        if arg != 0 {
            // Step 1: single vcpu, id 0.
            return Err(VfsError::InvalidInput.into());
        }
        if id != 0 {
            return Err(VfsError::InvalidInput.into());
        }
        let page = self.slot_page().ok_or(VfsError::InvalidInput)?;
        let vcpu = Arc::new(super::vcpu::KvmVcpu::new(page).map_err(|_| VfsError::Io)?);
        let fd = crate::file::add_file_like(vcpu, true).map_err(|_| VfsError::Io)?;
        Ok(fd as usize)
    }
}

impl FileLike for KvmVm {
    fn path(&self) -> Cow<'_, str> {
        Cow::Borrowed("/dev/kvm-vm")
    }

    fn validate_write_access(&self) -> StarryResult {
        Ok(())
    }

    fn read(&self, _dst: &mut IoDst) -> StarryResult<usize> {
        Ok(0)
    }

    fn write(&self, _src: &mut IoSrc) -> StarryResult<usize> {
        Err(VfsError::InvalidInput.into())
    }

    fn ioctl(&self, current: &UserTaskRef, cmd: u32, arg: usize) -> StarryResult<usize> {
        match cmd {
            uapi::KVM_SET_USER_MEMORY_REGION => self.set_user_memory_region(current, arg),
            uapi::KVM_CREATE_VCPU => self.create_vcpu(current, arg),
            // A few VM-level ioctls the probe does not use still deserve
            // sensible answers so a stock QEMU fails cleanly, not noisily.
            uapi::KVM_GET_API_VERSION => Ok(uapi::KVM_API_VERSION),
            _ => Err(VfsError::NotATty.into()),
        }
    }

    fn shared_mapping(&self, _offset: u64, _length: u64) -> StarryResult<Option<SharedMapping>> {
        Ok(None)
    }

    fn seek(&self, _pos: SeekFrom) -> StarryResult<u64> {
        Err(VfsError::InvalidInput.into())
    }
}

impl Pollable for KvmVm {
    fn poll(&self) -> IoEvents {
        IoEvents::empty()
    }

    unsafe fn register_shared(
        &self,
        _sink: &mut dyn axpoll::SharedRegistrationSink,
        _events: IoEvents,
    ) {
    }
}
