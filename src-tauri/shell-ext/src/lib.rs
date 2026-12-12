pub mod commands;

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_POINTER, HINSTANCE, S_FALSE,
    S_OK, TRUE,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::IExplorerCommand;

use commands::{RootFolderCommand, CLSID_FOLDERPAINTER_MENU};

static DLL_REF_COUNT: AtomicU32 = AtomicU32::new(0);

pub(crate) fn increment_ref_count() {
    DLL_REF_COUNT.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn decrement_ref_count() {
    let _ = DLL_REF_COUNT.fetch_update(Ordering::AcqRel, Ordering::Acquire, |prev| {
        Some(prev.saturating_sub(1))
    });
}

#[implement(IClassFactory)]
struct FolderPainterFactory;

impl FolderPainterFactory {
    fn new() -> Self {
        increment_ref_count();
        Self
    }
}

impl Drop for FolderPainterFactory {
    fn drop(&mut self) {
        decrement_ref_count();
    }
}

impl IClassFactory_Impl for FolderPainterFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = core::ptr::null_mut() };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if iid.is_null() {
            return Err(E_INVALIDARG.into());
        }

        let cmd: IExplorerCommand = RootFolderCommand::new().into();
        unsafe { cmd.query(iid, object).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            increment_ref_count();
        } else {
            decrement_ref_count();
        }
        Ok(())
    }
}

/// COM class factory entrypoint exported for the Explorer shell extension.
///
/// # Safety
/// Callers must pass valid COM pointers (`rclsid`, `riid`, `ppv`) matching Windows COM ABI rules.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    *ppv = core::ptr::null_mut();

    if rclsid.is_null() || riid.is_null() {
        return E_INVALIDARG;
    }

    if *rclsid != CLSID_FOLDERPAINTER_MENU {
        return CLASS_E_CLASSNOTAVAILABLE;
    }

    let factory: IClassFactory = FolderPainterFactory::new().into();
    factory.query(riid, ppv)
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if DLL_REF_COUNT.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[no_mangle]
pub extern "system" fn DllMain(
    _hinst_dll: HINSTANCE,
    _fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    TRUE
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::commands::{CommandEnumerator, SubCommand, SubCommandKind};
    use std::sync::{Arc, Mutex};
    use windows::Win32::UI::Shell::{IEnumExplorerCommand, ECF_HASSUBCOMMANDS, ECF_ISSEPARATOR};

    pub(crate) static TEST_COM_REF_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_com_factory_and_enumerator_batches() {
        let _ref_guard = TEST_COM_REF_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let initial_refs = DLL_REF_COUNT.load(Ordering::Acquire);
        {
            let mut factory_ptr: *mut c_void = core::ptr::null_mut();
            let hr = unsafe {
                DllGetClassObject(
                    &CLSID_FOLDERPAINTER_MENU,
                    &IClassFactory::IID,
                    &mut factory_ptr,
                )
            };
            assert_eq!(hr, S_OK);
            assert!(!factory_ptr.is_null());

            let factory: IClassFactory = unsafe { IClassFactory::from_raw(factory_ptr) };
            let root: IExplorerCommand = unsafe { factory.CreateInstance(None) }
                .expect("CreateInstance should return IExplorerCommand");
            let flags = unsafe { root.GetFlags() }.expect("GetFlags should succeed");
            assert_eq!(flags, ECF_HASSUBCOMMANDS.0 as u32);
            assert_eq!(DllCanUnloadNow(), S_FALSE);

            let items: Vec<IExplorerCommand> = vec![
                SubCommand::new(
                    SubCommandKind::ApplyPreset {
                        id: "red".to_string(),
                        title: "Crimson Red".to_string(),
                        icon_path: String::new(),
                    },
                    "folderpainter.exe".to_string(),
                    vec![],
                )
                .into(),
                SubCommand::new(
                    SubCommandKind::Separator {
                        id: "sep_0".to_string(),
                    },
                    "folderpainter.exe".to_string(),
                    vec![],
                )
                .into(),
                SubCommand::new(
                    SubCommandKind::RestoreDefault {
                        title: "Restore Default Icon".to_string(),
                        icon_path: String::new(),
                    },
                    "folderpainter.exe".to_string(),
                    vec![],
                )
                .into(),
            ];
            #[allow(clippy::arc_with_non_send_sync)]
            let enumerator: IEnumExplorerCommand = CommandEnumerator::new(Arc::new(items)).into();

            let mut batch: [Option<IExplorerCommand>; 2] = [None, None];
            let mut fetched = 0u32;
            let hr1 = unsafe { enumerator.Next(&mut batch, Some(&mut fetched)) };
            assert_eq!(hr1, S_OK);
            assert_eq!(fetched, 2);
            let sep_flags = unsafe { batch[1].as_ref().unwrap().GetFlags() }.unwrap();
            assert_eq!(sep_flags, ECF_ISSEPARATOR.0 as u32);

            let mut tail: [Option<IExplorerCommand>; 2] = [None, None];
            let mut fetched2 = 0u32;
            let hr2 = unsafe { enumerator.Next(&mut tail, Some(&mut fetched2)) };
            assert_eq!(hr2, S_FALSE);
            assert_eq!(fetched2, 1);
            assert!(tail[0].is_some());
            assert!(tail[1].is_none());

            unsafe { enumerator.Reset() }.expect("Reset should succeed");
            let cloned = unsafe { enumerator.Clone() }.expect("Clone should succeed");
            let mut one: [Option<IExplorerCommand>; 1] = [None];
            let mut fetched3 = 0u32;
            let hr3 = unsafe { cloned.Next(&mut one, Some(&mut fetched3)) };
            assert_eq!(hr3, S_OK);
            assert_eq!(fetched3, 1);
        }
        assert_eq!(DLL_REF_COUNT.load(Ordering::Acquire), initial_refs);
    }
}
