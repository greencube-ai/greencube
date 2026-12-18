#![allow(non_upper_case_globals)]
// ^ windows-rs constants are camelCase (e.g. UIA_ButtonControlTypeId), which
// would otherwise trigger non_upper_case_globals on every pattern match below.

//! Windows UI Automation (UIA) integration.
//!
//! Phase 3' of computer-use. Builds a structured text view of the active
//! window's accessible control tree so a text-only LLM can decide what to
//! interact with — no screenshot, no pixel coordinates.
//!
//! This module intentionally has no agent-loop logic yet. It exposes:
//!   - `initialize_com()` — per-thread COM apartment setup (STA, idempotent)
//!   - `view_active_window()` — capture one ViewSnapshot of the foreground
//!     window: indented text + a map from stable element id to the live
//!     IUIAutomationElement
//!
//! The view-id derivation follows the §5a plan: prefer the explicit
//! AutomationId when the app sets one (most Microsoft apps do), otherwise
//! hash (ControlType + Name + parent_id). RuntimeId is deliberately not
//! used as primary — it's unstable on some dynamic UIs.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use anyhow::{anyhow, Context, Result};
use windows::core::{BOOL, BSTR};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RPC_E_CHANGED_MODE, S_FALSE, S_OK, TRUE},
    System::{
        Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        Threading::{AttachThreadInput, GetCurrentThreadId},
        Variant::VARIANT,
    },
    UI::{
        Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
            IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern,
            IUIAutomationTogglePattern, IUIAutomationTreeWalker, IUIAutomationValuePattern,
            ScrollAmount, ScrollAmount_NoAmount, ScrollAmount_SmallDecrement,
            ScrollAmount_SmallIncrement, TreeScope_Descendants, UIA_AppBarControlTypeId,
            UIA_ButtonControlTypeId, UIA_CalendarControlTypeId, UIA_CheckBoxControlTypeId,
            UIA_ComboBoxControlTypeId, UIA_CustomControlTypeId, UIA_DataGridControlTypeId,
            UIA_DataItemControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
            UIA_GroupControlTypeId, UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId,
            UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId, UIA_InvokePatternId,
            UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId,
            UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_NamePropertyId,
            UIA_PaneControlTypeId, UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId,
            UIA_ScrollBarControlTypeId, UIA_ScrollPatternId, UIA_SelectionItemPatternId,
            UIA_SemanticZoomControlTypeId, UIA_SeparatorControlTypeId, UIA_SliderControlTypeId,
            UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId,
            UIA_TabControlTypeId, UIA_TabItemControlTypeId, UIA_TableControlTypeId,
            UIA_TextControlTypeId, UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId,
            UIA_TogglePatternId, UIA_ToolBarControlTypeId, UIA_ToolTipControlTypeId,
            UIA_TreeControlTypeId, UIA_TreeItemControlTypeId, UIA_ValuePatternId,
            UIA_WindowControlTypeId, UIA_CONTROLTYPE_ID,
        },
        WindowsAndMessaging::{
            BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos,
            ShowWindow, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW,
        },
    },
};

use crate::input;

/// Tree depth past which we don't recurse. 6 is enough for almost every
/// useful UI; deeper is typically nested chrome panes that the model
/// can't usefully target anyway.
const MAX_DEPTH: usize = 6;
/// Hard ceiling on elements per view. Complex apps (Word, Excel, browsers
/// pretending to expose UIA) routinely hit 200+; truncating that
/// aggressively used to hide real interactive elements. 400 is roomy
/// enough for most foreground windows while still capping prompt size.
const MAX_NODES: usize = 400;
/// Truncation length for `text="..."` previews on Edit elements. 80 chars
/// was too short to verify what the model just typed. Full value is still
/// available via the `read_text` action when needed.
const TEXT_TRUNCATE: usize = 240;

/// Initialize COM for the current thread as STA — what UIA needs.
///
/// Returns Ok on:
///   - S_OK   (we just initialized this thread)
///   - S_FALSE (already initialized as STA by something else)
/// Returns Err on:
///   - RPC_E_CHANGED_MODE (thread was previously initialized as MTA)
///   - any other HRESULT failure
///
/// The RPC_E_CHANGED_MODE case is the one we expect to learn about from
/// the probe. If we hit it on a Tauri worker thread later, the fix is the
/// same `std::thread::spawn` workaround we used for windows-capture.
pub fn initialize_com() -> Result<ComInitStatus> {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if hr == S_OK {
        Ok(ComInitStatus::FreshlyInitialized)
    } else if hr == S_FALSE {
        Ok(ComInitStatus::AlreadyStaThread)
    } else if hr == RPC_E_CHANGED_MODE {
        Err(anyhow!(
            "COM apartment mismatch (RPC_E_CHANGED_MODE 0x{:08x}): this thread \
             was previously initialized as MTA; UIA requires STA",
            RPC_E_CHANGED_MODE.0 as u32
        ))
    } else {
        Err(anyhow!(
            "CoInitializeEx failed with HRESULT 0x{:08x}",
            hr.0 as u32
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComInitStatus {
    /// CoInitializeEx returned S_OK — this thread had no apartment.
    FreshlyInitialized,
    /// CoInitializeEx returned S_FALSE — already STA.
    AlreadyStaThread,
}

/// One walk of the foreground window's UIA tree.
pub struct ViewSnapshot {
    /// Indented text representation, one element per line.
    pub text: String,
    /// id → live element handle; used by agent_uia to resolve action targets.
    pub elements: HashMap<String, IUIAutomationElement>,
    /// True when the walk hit MAX_NODES and stopped early.
    pub truncated: bool,
}

/// Capture one snapshot of the foreground window's UIA tree (foreground
/// mode — offscreen elements are filtered out).
/// Caller must have called `initialize_com()` first on this thread.
pub fn view_active_window() -> Result<ViewSnapshot> {
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Err(anyhow!("No foreground window"));
    }
    view_hwnd(hwnd, false)
}

/// Capture a snapshot of all top-level windows belonging to `pid` —
/// background mode. The agent's app is minimized so every element reports
/// offscreen; we KEEP offscreen elements here (`include_offscreen=true`)
/// since they're still drivable via UIA patterns. Walking every window of
/// the process means dialogs the app spawns (Save As, etc.) appear too.
pub fn view_process(pid: u32) -> Result<ViewSnapshot> {
    let windows = find_windows_for_pid(pid);
    if windows.is_empty() {
        return Err(anyhow!(
            "No windows found for process {pid} — the app may have closed"
        ));
    }

    let automation: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .context("CoCreateInstance(CUIAutomation) failed")?
    };
    let walker: IUIAutomationTreeWalker = unsafe {
        automation
            .ControlViewWalker()
            .context("ControlViewWalker failed")?
    };

    let mut out = String::new();
    let mut elements: HashMap<String, IUIAutomationElement> = HashMap::new();
    let mut state = WalkState {
        node_count: 0,
        truncated: false,
        include_offscreen: true,
    };

    for hwnd in windows {
        if state.truncated {
            break;
        }
        let root: IUIAutomationElement = match unsafe { automation.ElementFromHandle(hwnd) } {
            Ok(r) => r,
            Err(_) => continue, // window vanished between enum and now
        };
        visit(
            &walker,
            &root,
            0,
            None,
            None,
            &mut out,
            &mut elements,
            &mut state,
        )?;
    }

    if state.truncated {
        out.push_str(&format!(
            "… {}+ more elements hidden (hit {} node cap)\n",
            state.node_count - MAX_NODES,
            MAX_NODES
        ));
    }

    Ok(ViewSnapshot {
        text: out,
        elements,
        truncated: state.truncated,
    })
}

/// Walk one specific window's UIA tree.
fn view_hwnd(hwnd: HWND, include_offscreen: bool) -> Result<ViewSnapshot> {
    let automation: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .context("CoCreateInstance(CUIAutomation) failed")?
    };

    let root: IUIAutomationElement = unsafe {
        automation
            .ElementFromHandle(hwnd)
            .context("ElementFromHandle failed")?
    };

    let walker: IUIAutomationTreeWalker = unsafe {
        automation
            .ControlViewWalker()
            .context("ControlViewWalker failed")?
    };

    let mut out = String::new();
    let mut elements: HashMap<String, IUIAutomationElement> = HashMap::new();
    let mut state = WalkState {
        node_count: 0,
        truncated: false,
        include_offscreen,
    };

    visit(
        &walker,
        &root,
        0,
        None,
        None,
        &mut out,
        &mut elements,
        &mut state,
    )?;

    if state.truncated {
        out.push_str(&format!(
            "… {}+ more elements hidden (hit {} node cap)\n",
            state.node_count - MAX_NODES,
            MAX_NODES
        ));
    }

    Ok(ViewSnapshot {
        text: out,
        elements,
        truncated: state.truncated,
    })
}

// ---------------------------------------------------------------------------
// Window / process helpers — used by background mode to find, minimize,
// and enumerate the agent's launched app windows.
// ---------------------------------------------------------------------------

struct PidWindowCollector {
    target_pid: u32,
    windows: Vec<HWND>,
}

unsafe extern "system" fn collect_pid_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let collector = &mut *(lparam.0 as *mut PidWindowCollector);
    // Skip invisible helper / message-only windows and untitled windows —
    // we only want real app windows + dialogs.
    if !IsWindowVisible(hwnd).as_bool() {
        return TRUE;
    }
    if GetWindowTextLengthW(hwnd) == 0 {
        return TRUE;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == collector.target_pid {
        collector.windows.push(hwnd);
    }
    TRUE // keep enumerating
}

/// All visible, titled top-level windows belonging to `pid`. Includes
/// minimized windows (IsWindowVisible stays true when minimized) and any
/// dialogs the process has open.
pub fn find_windows_for_pid(pid: u32) -> Vec<HWND> {
    let mut collector = PidWindowCollector {
        target_pid: pid,
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_pid_windows),
            LPARAM(&mut collector as *mut _ as isize),
        );
    }
    collector.windows
}

struct AllWindowsCollector {
    windows: Vec<HWND>,
}

unsafe extern "system" fn collect_all_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let collector = &mut *(lparam.0 as *mut AllWindowsCollector);
    if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
        collector.windows.push(hwnd);
    }
    TRUE
}

/// Snapshot of every visible, titled top-level window right now. Used to
/// diff before/after an app launch so we can find the new window even for
/// UWP apps (where the launched process != the window-owning process).
pub fn list_top_windows() -> Vec<HWND> {
    let mut collector = AllWindowsCollector {
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_all_windows),
            LPARAM(&mut collector as *mut _ as isize),
        );
    }
    collector.windows
}

/// PID that owns a given window.
pub fn pid_for_window(hwnd: HWND) -> u32 {
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Off-screen coordinates — far beyond any real monitor.
const OFFSCREEN_X: i32 = -32000;
const OFFSCREEN_Y: i32 = -32000;

/// Move a window far off-screen. Unlike minimizing, the window stays in the
/// normal (restored) state, so it keeps rendering and its UIA tree stays
/// fully populated — many modern apps stop populating UIA when minimized.
/// The user sees nothing; the agent can still drive it.
pub fn move_window_offscreen(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            OFFSCREEN_X,
            OFFSCREEN_Y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Bring a previously off-screened window back onto the visible desktop and
/// focus it — used when the agent finishes so the user sees the result.
pub fn restore_window_onscreen(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, None, 80, 80, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    focus_window(hwnd);
}

/// Give keyboard focus to `hwnd`, even across processes. Synthetic typing
/// always lands on the OS foreground window, so background typing must
/// briefly focus the (off-screen, invisible) target first. The
/// AttachThreadInput dance bypasses Windows' foreground-change lock.
pub fn focus_window(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0 == hwnd.0 {
            return;
        }
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let our_thread = GetCurrentThreadId();
        let attached = fg_thread != 0
            && fg_thread != our_thread
            && AttachThreadInput(our_thread, fg_thread, true).as_bool();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(our_thread, fg_thread, false);
        }
    }
}

/// The main (first) visible top-level window of a process, if any.
pub fn main_window_for_pid(pid: u32) -> Option<HWND> {
    find_windows_for_pid(pid).into_iter().next()
}

struct WalkState {
    node_count: usize,
    truncated: bool,
    /// When false (foreground mode) offscreen elements are skipped — they
    /// can't be seen or interacted with. When true (background mode) we
    /// KEEP them, because a minimized window reports ALL of its elements
    /// as offscreen yet they're still drivable via UIA patterns.
    include_offscreen: bool,
}

/// One enumerated child of a node, with its properties already read once
/// so we can make filter decisions without re-querying.
struct ChildInfo {
    elem: IUIAutomationElement,
    control_type: UIA_CONTROLTYPE_ID,
    name: String,
}

fn collect_children(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
) -> Vec<ChildInfo> {
    let mut out = Vec::new();
    let mut cur_opt = unsafe { walker.GetFirstChildElement(parent) }.ok();
    while let Some(cur) = cur_opt.take() {
        let ct = unsafe { cur.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
        let name = read_bstr(|| unsafe { cur.CurrentName() });
        let next = unsafe { walker.GetNextSiblingElement(&cur) }.ok();
        out.push(ChildInfo {
            elem: cur,
            control_type: ct,
            name,
        });
        cur_opt = next;
    }
    out
}

fn visit(
    walker: &IUIAutomationTreeWalker,
    elem: &IUIAutomationElement,
    depth: usize,
    parent_id: Option<&str>,
    parent_window_name: Option<&str>,
    out: &mut String,
    elements: &mut HashMap<String, IUIAutomationElement>,
    state: &mut WalkState,
) -> Result<()> {
    if state.truncated {
        return Ok(());
    }
    if state.node_count >= MAX_NODES {
        state.truncated = true;
        return Ok(());
    }
    if depth > MAX_DEPTH {
        return Ok(());
    }

    // Read element properties. Any of these can fail if the element
    // disappeared during the walk — we tolerate by skipping rather than
    // aborting the whole walk.
    let offscreen = unsafe { elem.CurrentIsOffscreen() }
        .map(|b| b.as_bool())
        .unwrap_or(false);
    if offscreen && !state.include_offscreen {
        return Ok(());
    }

    let control_type = unsafe { elem.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
    let name = read_bstr(|| unsafe { elem.CurrentName() });
    let automation_id = read_bstr(|| unsafe { elem.CurrentAutomationId() });

    // Single child enumeration — feeds the three filter decisions below AND
    // the eventual recursion. Avoids re-walking siblings.
    let children = collect_children(walker, elem);

    // Filter A: redundant Window dup. When a Window has at least one
    // immediate child that's a same-named Window, this node is a structural
    // wrapper that adds nothing the inner Window doesn't show. Skip it,
    // recurse at the SAME depth so the inner Window stays at this layer.
    if control_type == UIA_WindowControlTypeId
        && !name.is_empty()
        && children
            .iter()
            .any(|c| c.control_type == UIA_WindowControlTypeId && c.name == name)
    {
        for child in &children {
            visit(
                walker,
                &child.elem,
                depth,
                parent_id,
                Some(name.as_str()),
                out,
                elements,
                state,
            )?;
            if state.truncated {
                return Ok(());
            }
        }
        return Ok(());
    }

    // Filter C: standard Win32 system menu. MenuBar with exactly one child
    // MenuItem named "System" or matching the enclosing window's title.
    // Real menubars have multiple items (File / Edit / View / ...) — this
    // rule won't false-positive.
    if control_type == UIA_MenuBarControlTypeId
        && children.len() == 1
        && children[0].control_type == UIA_MenuItemControlTypeId
        && (children[0].name == "System" || Some(children[0].name.as_str()) == parent_window_name)
    {
        return Ok(());
    }

    // Filter Pane/Group structural noise: no name, no AutomationId — these
    // are containers that exist for layout, not for targeting. Recurse so
    // their meaningful children still appear.
    if matches!(control_type, UIA_PaneControlTypeId | UIA_GroupControlTypeId)
        && name.is_empty()
        && automation_id.is_empty()
    {
        for child in &children {
            visit(
                walker,
                &child.elem,
                depth + 1,
                parent_id,
                parent_window_name,
                out,
                elements,
                state,
            )?;
            if state.truncated {
                return Ok(());
            }
        }
        return Ok(());
    }

    // Emit this node.
    let id = derive_stable_id(control_type, &name, &automation_id, parent_id);
    let type_label = control_type_label(control_type);
    let indent = "  ".repeat(depth);
    let name_block = if name.is_empty() {
        String::new()
    } else {
        format!(" {}", quote_name(&name))
    };
    out.push_str(&format!("{}{} {}{}", indent, id, type_label, name_block));

    // Inline attrs. MVP: text= on Edit only. Stub still returns None until
    // ValuePattern is wired with the read_text action set.
    if control_type == UIA_EditControlTypeId {
        if let Some(value) = read_value_pattern_value(elem) {
            out.push_str(&format!(
                " text={}",
                quote_name(&truncate(&value, TEXT_TRUNCATE))
            ));
        }
    }

    // Affordance annotation: which action verbs this element actually supports.
    // Lets the model avoid set_value on a non-Value element, etc.
    let tags = supported_action_tags(elem);
    if !tags.is_empty() {
        out.push_str(&format!(" can=[{}]", tags.join(",")));
    }
    out.push('\n');

    elements.insert(id.clone(), elem.clone());
    state.node_count += 1;

    // Update parent_window_name for descendants. A named Window resets it;
    // anything else passes the current value through.
    let next_parent_window_name = if control_type == UIA_WindowControlTypeId && !name.is_empty() {
        Some(name.as_str())
    } else {
        parent_window_name
    };

    for child in &children {
        if state.truncated {
            return Ok(());
        }
        visit(
            walker,
            &child.elem,
            depth + 1,
            Some(&id),
            next_parent_window_name,
            out,
            elements,
            state,
        )?;
    }
    Ok(())
}

/// The action verbs this element actually supports, derived from its real UIA
/// patterns. Annotated into the view so the model only picks actions an element
/// can perform — targeting a non-Value element with set_value (the status-bar
/// "Text" label in Notepad) is exactly the failure that burned steps on both
/// Qwen and LFM2.5. Order is the recommended-preference order.
fn supported_action_tags(elem: &IUIAutomationElement) -> Vec<&'static str> {
    let mut tags: Vec<&'static str> = Vec::new();
    let supports_value =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .is_ok();
    let supports_invoke =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
            .is_ok();
    let supports_toggle =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
            .is_ok();
    let supports_select = unsafe {
        elem.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    }
    .is_ok();
    let focusable = unsafe { elem.CurrentIsKeyboardFocusable() }
        .map(|b| b.as_bool())
        .unwrap_or(false);

    if supports_invoke || supports_toggle || supports_select {
        tags.push("click");
    }
    if focusable {
        // Keyboard-focusable elements accept the `type` action (which types at
        // the focused element) and `focus`.
        tags.push("type");
    }
    if supports_value {
        tags.push("set_value");
    }
    tags
}

/// Read an Edit's current value via ValuePattern. Returns None when the
/// element doesn't support ValuePattern or has no value.
fn read_value_pattern_value(elem: &IUIAutomationElement) -> Option<String> {
    let pat: IUIAutomationValuePattern =
        unsafe { elem.GetCurrentPatternAs(UIA_ValuePatternId) }.ok()?;
    let bstr = unsafe { pat.CurrentValue() }.ok()?;
    let s = bstr.to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn read_bstr<F: FnOnce() -> windows::core::Result<BSTR>>(f: F) -> String {
    f().map(|s| s.to_string()).unwrap_or_default()
}

fn quote_name(s: &str) -> String {
    // Strip control chars and embedded quotes so the view stays single-line
    // and parseable-by-eye for the model.
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '"' => '\'',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    format!("\"{cleaned}\"")
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}…")
    }
}

/// §5a — stable id derivation.
/// Prefer explicit AutomationId. Otherwise hash (ControlType + Name + parent).
fn derive_stable_id(
    control_type: UIA_CONTROLTYPE_ID,
    name: &str,
    automation_id: &str,
    parent_id: Option<&str>,
) -> String {
    let prefix = type_prefix(control_type);
    let basis = if !automation_id.is_empty() {
        // Explicit dev-set id wins. Hash it anyway so the surface format is
        // consistent (4-hex) instead of variable-length raw AutomationIds.
        format!("aid:{automation_id}")
    } else {
        format!(
            "ct:{}|name:{}|parent:{}",
            control_type.0,
            name,
            parent_id.unwrap_or("")
        )
    };
    let mut hasher = DefaultHasher::new();
    basis.hash(&mut hasher);
    let h = hasher.finish();
    // 4 hex chars — 65k bucket, plenty for ≤200 elements per view.
    format!("{}{:04x}", prefix, (h & 0xffff))
}

/// One-letter visual prefix on each id. Not load-bearing — the full
/// `control_type_label` on the same line is what the model targets by.
/// Some letters intentionally collide across types (e.g. 'T' for Text and
/// Tab); the label disambiguates and the 4-hex suffix keeps full ids unique.
fn type_prefix(t: UIA_CONTROLTYPE_ID) -> char {
    match t {
        UIA_WindowControlTypeId => 'W',
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => 'B',
        UIA_EditControlTypeId => 'E',
        UIA_CheckBoxControlTypeId => 'X',
        UIA_RadioButtonControlTypeId => 'R',
        UIA_MenuControlTypeId | UIA_MenuBarControlTypeId => 'M',
        UIA_MenuItemControlTypeId => 'I',
        UIA_ListControlTypeId => 'L',
        UIA_ListItemControlTypeId => 'l',
        UIA_ComboBoxControlTypeId => 'C',
        UIA_CalendarControlTypeId => 'c',
        UIA_TabControlTypeId => 'T',
        UIA_TabItemControlTypeId => 't',
        UIA_TextControlTypeId => 'x',
        UIA_HyperlinkControlTypeId => 'H',
        UIA_HeaderControlTypeId => 'h',
        UIA_HeaderItemControlTypeId => 'k',
        UIA_ImageControlTypeId => 'i',
        UIA_PaneControlTypeId => 'P',
        UIA_GroupControlTypeId => 'G',
        UIA_DocumentControlTypeId => 'O',
        UIA_StatusBarControlTypeId => 'S',
        UIA_TitleBarControlTypeId => 'r',
        UIA_ToolBarControlTypeId => 'b',
        UIA_ToolTipControlTypeId => 'p',
        UIA_ProgressBarControlTypeId => 'p',
        UIA_ScrollBarControlTypeId => 'q',
        UIA_SliderControlTypeId => 's',
        UIA_SpinnerControlTypeId => 'n',
        UIA_SeparatorControlTypeId => '-',
        UIA_TreeControlTypeId => 'D',
        UIA_TreeItemControlTypeId => 'd',
        UIA_DataGridControlTypeId => 'D',
        UIA_DataItemControlTypeId => 'd',
        UIA_TableControlTypeId => 'a',
        UIA_ThumbControlTypeId => '.',
        UIA_SemanticZoomControlTypeId => 'z',
        UIA_AppBarControlTypeId => 'A',
        UIA_CustomControlTypeId => 'U',
        _ => '?',
    }
}

fn control_type_label(t: UIA_CONTROLTYPE_ID) -> &'static str {
    match t {
        UIA_WindowControlTypeId => "Window",
        UIA_ButtonControlTypeId => "Button",
        UIA_SplitButtonControlTypeId => "SplitButton",
        UIA_EditControlTypeId => "Edit",
        UIA_CheckBoxControlTypeId => "CheckBox",
        UIA_RadioButtonControlTypeId => "RadioButton",
        UIA_MenuControlTypeId => "Menu",
        UIA_MenuBarControlTypeId => "MenuBar",
        UIA_MenuItemControlTypeId => "MenuItem",
        UIA_ListControlTypeId => "List",
        UIA_ListItemControlTypeId => "ListItem",
        UIA_ComboBoxControlTypeId => "ComboBox",
        UIA_CalendarControlTypeId => "Calendar",
        UIA_TabControlTypeId => "Tab",
        UIA_TabItemControlTypeId => "TabItem",
        UIA_TextControlTypeId => "Text",
        UIA_HyperlinkControlTypeId => "Hyperlink",
        UIA_HeaderControlTypeId => "Header",
        UIA_HeaderItemControlTypeId => "HeaderItem",
        UIA_ImageControlTypeId => "Image",
        UIA_PaneControlTypeId => "Pane",
        UIA_GroupControlTypeId => "Group",
        UIA_DocumentControlTypeId => "Document",
        UIA_StatusBarControlTypeId => "StatusBar",
        UIA_TitleBarControlTypeId => "TitleBar",
        UIA_ToolBarControlTypeId => "ToolBar",
        UIA_ToolTipControlTypeId => "ToolTip",
        UIA_ProgressBarControlTypeId => "ProgressBar",
        UIA_ScrollBarControlTypeId => "ScrollBar",
        UIA_SliderControlTypeId => "Slider",
        UIA_SpinnerControlTypeId => "Spinner",
        UIA_SeparatorControlTypeId => "Separator",
        UIA_TreeControlTypeId => "Tree",
        UIA_TreeItemControlTypeId => "TreeItem",
        UIA_DataGridControlTypeId => "DataGrid",
        UIA_DataItemControlTypeId => "DataItem",
        UIA_TableControlTypeId => "Table",
        UIA_ThumbControlTypeId => "Thumb",
        UIA_SemanticZoomControlTypeId => "SemanticZoom",
        UIA_AppBarControlTypeId => "AppBar",
        UIA_CustomControlTypeId => "Custom",
        _ => "Unknown",
    }
}

// ---------------------------------------------------------------------------
// Action execution
//
// The agent loop receives a JSON action targeting an element by view id,
// resolves the id to a live IUIAutomationElement via the snapshot's map,
// then calls one of these wrappers. Liveness is checked first — if the
// element is gone (window closed, dialog dismissed), we return a soft
// error that the loop turns into a re-prompt rather than aborting.
// ---------------------------------------------------------------------------

/// §5b — liveness check. Reading any cheap property fails if the underlying
/// element is gone. ControlType is the cheapest. Returns Err on dead element.
pub fn validate_alive(elem: &IUIAutomationElement) -> Result<()> {
    unsafe { elem.CurrentControlType() }
        .map(|_| ())
        .map_err(|_| anyhow!("element is no longer alive — view was stale"))
}

/// Human-readable name plus automation id used by the deterministic action
/// boundary before an agent invokes a live control. Some icon buttons have no
/// visible name but still expose an id such as `sendButton`.
pub fn element_security_label(elem: &IUIAutomationElement) -> Result<String> {
    validate_alive(elem)?;
    let name = read_bstr(|| unsafe { elem.CurrentName() });
    let automation_id = read_bstr(|| unsafe { elem.CurrentAutomationId() });
    Ok(format!("{name} {automation_id}"))
}

pub fn focus_element(elem: &IUIAutomationElement) -> Result<()> {
    validate_alive(elem)?;
    unsafe { elem.SetFocus() }.map_err(|e| anyhow!("SetFocus failed: {e:?}"))
}

/// Click via UIA pattern fallback chain: Invoke → Toggle → SelectionItem →
/// focus + synthetic mouse click at the element's bounding-rect center.
pub fn click_element(elem: &IUIAutomationElement) -> Result<()> {
    validate_alive(elem)?;

    if let Ok(invoke) =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
    {
        return unsafe { invoke.Invoke() }
            .map_err(|e| anyhow!("InvokePattern.Invoke failed: {e:?}"));
    }
    if let Ok(toggle) =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
    {
        return unsafe { toggle.Toggle() }
            .map_err(|e| anyhow!("TogglePattern.Toggle failed: {e:?}"));
    }
    if let Ok(selitem) = unsafe {
        elem.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    } {
        return unsafe { selitem.Select() }
            .map_err(|e| anyhow!("SelectionItemPattern.Select failed: {e:?}"));
    }

    // Last resort: focus + synthetic mouse click at bounding-rect center.
    // This handles custom-rendered buttons that don't implement any pattern.
    unsafe { elem.SetFocus() }.ok();
    let rect = unsafe { elem.CurrentBoundingRectangle() }
        .map_err(|e| anyhow!("CurrentBoundingRectangle failed: {e:?}"))?;
    let cx = ((rect.left + rect.right) / 2) as i32;
    let cy = ((rect.top + rect.bottom) / 2) as i32;
    input::click_at(cx, cy, "left")
}

pub fn set_value_element(elem: &IUIAutomationElement, text: &str) -> Result<()> {
    validate_alive(elem)?;
    let pat: IUIAutomationValuePattern = unsafe { elem.GetCurrentPatternAs(UIA_ValuePatternId) }
        .map_err(|_| {
            anyhow!("element does not support ValuePattern — try 'type' or 'focus' + 'type'")
        })?;
    let bstr = BSTR::from(text);
    unsafe { pat.SetValue(&bstr) }.map_err(|e| anyhow!("ValuePattern.SetValue failed: {e:?}"))
}

/// Read an element's current text. Prefers ValuePattern.CurrentValue;
/// falls back to the element's Name when ValuePattern isn't supported.
pub fn read_text_element(elem: &IUIAutomationElement) -> Result<String> {
    validate_alive(elem)?;
    if let Ok(pat) =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
    {
        if let Ok(bstr) = unsafe { pat.CurrentValue() } {
            let s = bstr.to_string();
            if !s.is_empty() {
                return Ok(s);
            }
        }
    }
    // Fallback to Name; some Text/Edit elements expose their value here.
    Ok(read_bstr(|| unsafe { elem.CurrentName() }))
}

/// Scroll an element. Uses ScrollPattern if available, otherwise focuses
/// the element and presses arrow keys via enigo.
pub fn scroll_element(elem: &IUIAutomationElement, direction: &str, amount: u32) -> Result<()> {
    validate_alive(elem)?;
    let dir = direction.trim().to_lowercase();

    if let Ok(pat) =
        unsafe { elem.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }
    {
        let (h, v): (ScrollAmount, ScrollAmount) = match dir.as_str() {
            "up" => (ScrollAmount_NoAmount, ScrollAmount_SmallDecrement),
            "down" => (ScrollAmount_NoAmount, ScrollAmount_SmallIncrement),
            "left" => (ScrollAmount_SmallDecrement, ScrollAmount_NoAmount),
            "right" => (ScrollAmount_SmallIncrement, ScrollAmount_NoAmount),
            other => return Err(anyhow!("unknown scroll direction '{other}'")),
        };
        for _ in 0..amount.max(1) {
            unsafe { pat.Scroll(h, v) }
                .map_err(|e| anyhow!("ScrollPattern.Scroll failed: {e:?}"))?;
        }
        return Ok(());
    }

    // Fallback: focus + arrow keys
    let _ = unsafe { elem.SetFocus() };
    let key = match dir.as_str() {
        "up" => "up",
        "down" => "down",
        "left" => "left",
        "right" => "right",
        other => return Err(anyhow!("unknown scroll direction '{other}'")),
    };
    for _ in 0..amount.max(1) {
        input::press_key(key)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Find-by-name — semantic targeting that doesn't need a view-id
//
// The agent can plan actions like {"type":"click_by_name","target":"Seven"}
// without having to first capture a view. At execution time we walk the
// LIVE foreground window's UIA tree and find the first descendant whose
// Name property matches. Lets the model batch confident plans for routine
// apps (Calculator, Notepad, common dialogs) without per-step verification.
// ---------------------------------------------------------------------------

/// Find the first descendant of the foreground window whose Name property
/// matches `name` exactly. Search is case-sensitive (UIA's default).
pub fn find_by_name(name: &str) -> Result<IUIAutomationElement> {
    let automation: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .context("CoCreateInstance(CUIAutomation) failed")?
    };
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Err(anyhow!("No foreground window"));
    }
    let root: IUIAutomationElement = unsafe {
        automation
            .ElementFromHandle(hwnd)
            .context("ElementFromHandle failed for foreground window")?
    };

    let variant: VARIANT = VARIANT::from(name);
    let condition = unsafe {
        automation
            .CreatePropertyCondition(UIA_NamePropertyId, &variant)
            .map_err(|e| anyhow!("CreatePropertyCondition for Name='{name}' failed: {e:?}"))?
    };

    let elem = unsafe {
        root.FindFirst(TreeScope_Descendants, &condition)
            .map_err(|e| {
                anyhow!("No element named '{name}' found in the foreground window: {e:?}")
            })?
    };
    Ok(elem)
}

pub fn click_by_name(name: &str) -> Result<()> {
    let elem = find_by_name(name)?;
    click_element(&elem)
}

pub fn set_value_by_name(name: &str, text: &str) -> Result<()> {
    let elem = find_by_name(name)?;
    set_value_element(&elem, text)
}

pub fn focus_by_name(name: &str) -> Result<()> {
    let elem = find_by_name(name)?;
    focus_element(&elem)
}

/// Background-mode by-name resolution. Unlike `find_by_name` (which only
/// searches the foreground window), this searches every top-level window
/// of `pid` — the agent's launched app is minimized and never foreground,
/// so foreground search would miss it entirely or hit the user's window.
pub fn find_by_name_in_pid(pid: u32, name: &str) -> Result<IUIAutomationElement> {
    let windows = find_windows_for_pid(pid);
    if windows.is_empty() {
        return Err(anyhow!(
            "No windows for process {pid} — the app may have closed"
        ));
    }

    let automation: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .context("CoCreateInstance(CUIAutomation) failed")?
    };
    let variant: VARIANT = VARIANT::from(name);
    let condition = unsafe {
        automation
            .CreatePropertyCondition(UIA_NamePropertyId, &variant)
            .map_err(|e| anyhow!("CreatePropertyCondition for Name='{name}' failed: {e:?}"))?
    };

    for hwnd in windows {
        let root: IUIAutomationElement = match unsafe { automation.ElementFromHandle(hwnd) } {
            Ok(r) => r,
            Err(_) => continue, // window vanished between enum and now
        };
        if let Ok(elem) = unsafe { root.FindFirst(TreeScope_Descendants, &condition) } {
            return Ok(elem);
        }
    }
    Err(anyhow!(
        "No element named '{name}' found in any window of process {pid}"
    ))
}

pub fn click_by_name_in_pid(pid: u32, name: &str) -> Result<()> {
    let elem = find_by_name_in_pid(pid, name)?;
    click_element(&elem)
}

pub fn set_value_by_name_in_pid(pid: u32, name: &str, text: &str) -> Result<()> {
    let elem = find_by_name_in_pid(pid, name)?;
    set_value_element(&elem, text)
}

pub fn focus_by_name_in_pid(pid: u32, name: &str) -> Result<()> {
    let elem = find_by_name_in_pid(pid, name)?;
    focus_element(&elem)
}
