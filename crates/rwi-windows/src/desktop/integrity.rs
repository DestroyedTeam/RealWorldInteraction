//! Target process integrity (UIPI), executable name, and ARM64/WOW64 inspection.
use super::{Handle, api};
use crate::integrity_policy::{
    TargetSecurityFacts, infer_uipi_from_access_denied, integrity_label, process_arch_label,
    uipi_blocks,
};
use rwi_core::{Result, fault, operation::native_call};
use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::*,
        Security::*,
        System::{SystemInformation::IMAGE_FILE_MACHINE, Threading::*},
    },
    core::PWSTR,
};

fn read_token_integrity(token: HANDLE) -> Result<(u32, bool, bool)> {
    let mut elevated = 0u32;
    let mut returned = 0u32;
    api("target_token_elevation_unavailable", unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevated as *mut u32).cast()),
            size_of::<u32>() as u32,
            &mut returned,
        )
    })?;
    let mut ui_access = 0u32;
    api("target_token_uiaccess_unavailable", unsafe {
        GetTokenInformation(
            token,
            TokenUIAccess,
            Some((&mut ui_access as *mut u32).cast()),
            size_of::<u32>() as u32,
            &mut returned,
        )
    })?;
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed < size_of::<TOKEN_MANDATORY_LABEL>() as u32 || needed > 65536 {
        return Err(fault(
            "target_token_integrity_invalid",
            "Target integrity label exceeded bounded buffer.",
        ));
    }
    let capacity = needed;
    let mut buffer = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
    api("target_token_integrity_unavailable", unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            capacity,
            &mut needed,
        )
    })?;
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid };
    if !unsafe { IsValidSid(sid) }.as_bool() {
        return Err(fault(
            "target_token_integrity_invalid",
            "Target integrity SID is invalid.",
        ));
    }
    let count = unsafe { *GetSidSubAuthorityCount(sid) };
    if count == 0 {
        return Err(fault(
            "target_token_integrity_invalid",
            "Target integrity SID has no RID.",
        ));
    }
    let rid = unsafe { *GetSidSubAuthority(sid, u32::from(count) - 1) };
    Ok((rid, elevated != 0, ui_access != 0))
}

fn current_agent_integrity() -> Result<(u32, bool)> {
    let mut token = HANDLE::default();
    api("agent_token_unavailable", unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
    })?;
    let token = Handle(token);
    let (rid, _elevated, ui_access) = read_token_integrity(token.0)?;
    Ok((rid, ui_access))
}

fn query_process_arch(process: HANDLE) -> Option<&'static str> {
    let mut process_machine = IMAGE_FILE_MACHINE(0);
    let mut native_machine = IMAGE_FILE_MACHINE(0);
    unsafe { IsWow64Process2(process, &mut process_machine, Some(&mut native_machine)) }
        .ok()
        .map(|_| process_arch_label(process_machine.0, native_machine.0))
}

fn query_process_image_path(process: HANDLE) -> Option<String> {
    const CAPACITIES: [usize; 4] = [512, 2048, 8192, 32_768];
    for cap in CAPACITIES {
        let mut buf = vec![0u16; cap];
        let mut len = cap as u32;
        match unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        } {
            Ok(()) => {
                let full = String::from_utf16_lossy(&buf[..len as usize])
                    .trim()
                    .to_owned();
                return (!full.is_empty()).then_some(full);
            }
            Err(err) if err.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult() => continue,
            Err(_) => return None,
        }
    }
    None
}

fn query_process_name(process: HANDLE) -> Option<String> {
    let full = query_process_image_path(process)?;
    let base = full
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&full)
        .trim()
        .to_owned();
    (!base.is_empty()).then_some(base)
}

/// RAII guard holding a read-only `PROCESS_QUERY_LIMITED_INFORMATION` handle
/// so Windows cannot recycle the verified PID while a wake message or geometry
/// operation is in flight.
pub(crate) struct PinnedProcessHandle(#[allow(dead_code)] Handle);

impl PinnedProcessHandle {
    /// Query the pinned process creation timestamp (`FILETIME` 100ns ticks)
    /// directly from the held kernel handle without reopening the PID.
    pub(crate) fn process_created(&self) -> Option<u64> {
        let (mut created, mut exit, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetProcessTimes(self.0.0, &mut created, &mut exit, &mut kernel, &mut user) }
            .ok()?;
        Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// Read-only full executable image path lookup returning a kernel-pinned process
/// handle for the duration of pre-message exclusion checks and wake dispatch.
/// Fails closed (`None`) when access is denied or the PID is unavailable.
pub(crate) fn pinned_process_image_path_for_pid(pid: u32) -> Option<(String, PinnedProcessHandle)> {
    if pid == 0 {
        return None;
    }
    let process =
        Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let path = query_process_image_path(process.0)?;
    Some((path, PinnedProcessHandle(process)))
}

/// Lightweight read-only executable basename lookup for window discovery attribution.
/// Fails soft to `None` when access is denied (e.g. elevated/protected processes).
pub(crate) fn process_name_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let process =
        Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    query_process_name(process.0).map(|mut name| {
        let mut end = name.len().min(256);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
        name
    })
}

/// Read-only inspection of target PID integrity level, UIPI compatibility,
/// executable basename and ARM64/x64/x86 execution architecture. Never opens
/// the process with write rights. Fails closed on `ERROR_ACCESS_DENIED`.
pub(crate) fn inspect_target_process(pid: u32) -> TargetSecurityFacts {
    let agent = current_agent_integrity().ok();
    let agent_rid = agent.map(|(rid, _)| rid);
    let agent_ui_access = agent.map(|(_, ua)| ua);
    let base = TargetSecurityFacts {
        target_pid: pid,
        process_name: None,
        agent_integrity_rid: agent_rid,
        agent_integrity: agent_rid.map(integrity_label),
        agent_ui_access,
        target_integrity_rid: None,
        target_integrity: None,
        target_elevated: None,
        uipi_blocked: None,
        uipi_inferred_from_access_denied: None,
        process_arch: None,
        probe_error: None,
    };
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => Handle(handle),
        Err(error) => {
            let code = error.code().0 as u32;
            let inferred = infer_uipi_from_access_denied(agent_rid, code);
            return TargetSecurityFacts {
                uipi_blocked: inferred,
                uipi_inferred_from_access_denied: inferred.filter(|&b| b),
                probe_error: Some(format!("OpenProcess(0x{code:08x})")),
                ..base
            };
        }
    };
    let process_name = query_process_name(process.0);
    let process_arch = query_process_arch(process.0);
    let mut token = HANDLE::default();
    if let Err(error) = unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) } {
        let code = error.code().0 as u32;
        let inferred = infer_uipi_from_access_denied(agent_rid, code);
        return TargetSecurityFacts {
            process_name,
            process_arch,
            uipi_blocked: inferred,
            uipi_inferred_from_access_denied: inferred.filter(|&b| b),
            probe_error: Some(format!("OpenProcessToken(0x{code:08x})")),
            ..base
        };
    }
    let token = Handle(token);
    match read_token_integrity(token.0) {
        Ok((target_rid, target_elevated, _target_ui_access)) => {
            let blocked = agent.map(|(a_rid, a_ua)| uipi_blocks(a_rid, a_ua, target_rid));
            TargetSecurityFacts {
                process_name,
                target_integrity_rid: Some(target_rid),
                target_integrity: Some(integrity_label(target_rid)),
                target_elevated: Some(target_elevated),
                uipi_blocked: blocked,
                process_arch,
                ..base
            }
        }
        Err(error) => TargetSecurityFacts {
            process_name,
            process_arch,
            probe_error: Some(error.code),
            ..base
        },
    }
}

/// Fail closed before SendInput / PostMessage if UIPI is proven to block this
/// agent from delivering input to a higher-integrity target window.
pub(crate) fn require_uipi_compatible(pid: u32) -> Result<TargetSecurityFacts> {
    let _call = native_call("windows_uipi_integrity_check")?;
    let facts = inspect_target_process(pid);
    if facts.uipi_blocked == Some(true) {
        let mut error = fault(
            "uipi_integrity_mismatch",
            "Target window runs at a higher Windows Integrity Level than rwi-agent; UIPI silently drops lower-IL input. Launch the target at matching IL or use an explicitly authorized matching-privilege agent; no input was sent.",
        );
        error.diagnostic = Some(Box::new(serde_json::to_value(&facts).unwrap_or_default()));
        return Err(error);
    }
    Ok(facts)
}
