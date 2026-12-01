//! Flow blocks: waits, conditions, loops, error handling, locks and custom block
//! calls.

use super::*;

/// How often `WaitForKey` looks at the held keys, in ms.
const KEY_POLL_MS: f64 = 5.0;
/// How often `WaitForApp` lists the running programs, in ms.
const APP_POLL_MS: f64 = 250.0;
/// How often `WaitForClipboard` reads the clipboard, in ms.
const CLIPBOARD_POLL_MS: f64 = 200.0;

/// What `run_block` does after a flow block.
pub(super) enum Next {
    /// Goes on to the next block.
    Go,
    /// Ends this strand (a stop block, or a stop while waiting).
    Stop,
    /// Unwinds to the caller with this flow.
    Exit(Flow),
}

/// Runs one flow block, recursing into `run_block` for its bodies.
pub(super) fn run_control_block(
    ins: &Instruction,
    ctx: &mut ExecCtx,
    depth: u32,
    wait_schedule: &mut Option<Instant>,
) -> Result<Next, String> {
    match &ins.kind {
        InstructionKind::Wait(duration) => {
            return run_wait(ins, duration, ctx, depth, wait_schedule);
        }
        InstructionKind::RunWithin { duration, body } => {
            if host_clock::enabled() {
                ctx.error_block = ins.id.clone();
                return Err("Run within requires the desktop clock".into());
            }
            if !ctx.pressed_keys.is_empty()
                || !ctx.pressed_buttons.is_empty()
                || ctx.gamepad.as_ref().is_some_and(|lease| lease.is_active())
                || ctx.controller.is_some()
            {
                ctx.error_block = ins.id.clone();
                return Err("Run within requires a strand without held input".into());
            }
            let duration = ctx.resolve(duration, depth)?.eval_number()?;
            let duration = Duration::try_from_secs_f64(duration / 1000.0)
                .ok()
                .filter(|duration| !duration.is_zero())
                .and_then(|duration| Instant::now().checked_add(duration))
                .ok_or_else(|| {
                    ctx.error_block = ins.id.clone();
                    "Run within requires a positive time in milliseconds".to_string()
                })?;
            let parent = ctx.deadline;
            ctx.deadline = parent.within(Deadline::at(duration));
            let result = run_block(body, ctx, depth);
            let expired = ctx.scoped_time();
            let controller = ctx.controller.take().map(|session| session.finish());
            ctx.deadline = parent;
            if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
                return Ok(Next::Stop);
            }
            expired.inspect_err(|_| ctx.error_block = ins.id.clone())?;
            let flow = result?;
            if let Some(outcome) = controller {
                outcome.inspect_err(|_| ctx.error_block = ins.id.clone())?;
            }
            if flow != Flow::Normal {
                return Ok(Next::Exit(flow));
            }
        }
        InstructionKind::WithLock { name, body } => {
            let name = match ctx.resolve(name, depth).and_then(|v| v.eval_text()) {
                Ok(name) => name,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Lock", e)?;
                    return Ok(Next::Go);
                }
            };
            let stop = ctx.stop_flag.clone();
            let Some(_guard) =
                crate::macros::locks::acquire(&name, Duration::from_millis(50), || {
                    stop.as_ref().is_some_and(stop_requested)
                })
            else {
                return Ok(Next::Stop);
            };
            let flow = run_block(body, ctx, depth)?;
            if flow != Flow::Normal {
                return Ok(Next::Exit(flow));
            }
        }
        InstructionKind::InWindow {
            pattern,
            by,
            front,
            or_front,
            body,
        } => {
            let target = ctx
                .resolve(pattern, depth)
                .and_then(|v| v.eval_text())
                .and_then(|p| Ok((p, by.parse::<crate::window::MatchBy>()?)));
            let (pattern, by) = match target {
                Ok(target) => target,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "In window", e)?;
                    return Ok(Next::Go);
                }
            };
            let flow = match in_window(ctx, &pattern, by, *front, *or_front) {
                Ok(scope) => scope.run(body, ctx, depth)?,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "In window", e)?;
                    return Ok(Next::Go);
                }
            };
            if flow != Flow::Normal {
                return Ok(Next::Exit(flow));
            }
        }
        InstructionKind::WithInputBlocked { body } => {
            let _blocked = crate::recording::key_rules::block_all_input();
            let flow = run_block(body, ctx, depth)?;
            if flow != Flow::Normal {
                return Ok(Next::Exit(flow));
            }
        }
        InstructionKind::Return(value) => {
            let resolved = ctx.resolve(value, depth)?;
            return Ok(Next::Exit(Flow::Return(resolved.eval()?)));
        }
        InstructionKind::EscapeLoop => return Ok(Next::Exit(Flow::Break)),
        InstructionKind::ContinueLoop => return Ok(Next::Exit(Flow::Continue)),
        InstructionKind::Stop { scope } => {
            crate::run_log::info(&ctx.source, format!("Stopped {scope:?} by a stop block"));
            if let Some(flag) = &ctx.stop_flag {
                flag.stop(*scope);
            }
            if *scope != StopScope::OtherStrands {
                return Ok(Next::Stop);
            }
        }
        InstructionKind::ThrowError(message) => {
            let message = ctx
                .resolve(message, depth)
                .and_then(|v| v.eval_text())
                .unwrap_or_else(|e| e);
            ctx.error_block = ins.id.clone();
            let message = if message.is_empty() {
                "error".to_string()
            } else {
                message
            };
            #[cfg(blockwork_run_trace)]
            if let Some(trace) = &ctx.trace {
                trace.thrown(&ins.id, &message);
            }
            #[cfg(all(test, blockwork_nested_trace_proof))]
            super::trace_proof::record_throw(&ins.id, &message, &ctx.param_env);
            return Err(message);
        }
        InstructionKind::InvokeBoundNativeButton {
            selector,
            duration,
            body,
        } => {
            return super::bound_button::run(ins, selector, duration, body, ctx, depth);
        }
        InstructionKind::TryCatch { body, catch_body } => {
            ctx.try_depth += 1;
            let result = run_block(body, ctx, depth);
            ctx.try_depth -= 1;
            if ctx.deadline.limit().is_some() {
                if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
                    return Ok(Next::Stop);
                }
                ctx.scoped_time()?;
            }
            match result {
                Ok(Flow::Normal) => {}
                Ok(flow) => return Ok(Next::Exit(flow)),
                Err(message) => {
                    crate::run_log::info(&ctx.source, format!("Handled error: {message}"));
                    ctx.error_block.clear();
                    LAST_ERROR.with(|e| *e.borrow_mut() = message);
                    let flow = run_block(catch_body, ctx, depth)?;
                    if flow != Flow::Normal {
                        return Ok(Next::Exit(flow));
                    }
                }
            }
        }
        InstructionKind::Retry { count, delay, body } => {
            let attempts = ctx.resolve(count, depth).and_then(|v| v.eval_number());
            let delay_ms = ctx.resolve(delay, depth).and_then(|v| v.eval_number());
            let (attempts, delay_ms) = match (attempts, delay_ms) {
                (Ok(a), Ok(d)) => (a.max(1.0).round() as u64, d),
                (Err(e), _) | (_, Err(e)) => {
                    soft_fail(ctx, &ins.id, "Retry", e)?;
                    return Ok(Next::Go);
                }
            };
            for attempt in 1..=attempts {
                ctx.try_depth += 1;
                let result = run_block(body, ctx, depth);
                ctx.try_depth -= 1;
                ctx.scoped_time()?;
                let message = match result {
                    Ok(Flow::Normal) => break,
                    Ok(flow) => return Ok(Next::Exit(flow)),
                    Err(message) => message,
                };
                ctx.error_block.clear();
                LAST_ERROR.with(|e| *e.borrow_mut() = message.clone());
                if attempt == attempts {
                    soft_fail(
                        ctx,
                        &ins.id,
                        "Retry",
                        format!("gave up after {attempts} attempts: {message}"),
                    )?;
                    break;
                }
                crate::run_log::info(
                    &ctx.source,
                    format!("Attempt {attempt} of {attempts} failed: {message}"),
                );
                if sleep_unless_stopped(ctx, delay_ms) {
                    break;
                }
                ctx.scoped_time()?;
            }
        }
        InstructionKind::WaitUntil {
            condition,
            timeout,
            error_timeout,
        } => {
            let (timeout, error_timeout) = match (|| {
                Ok::<_, String>((
                    optional_number(ctx, depth, timeout.as_ref(), 0.0)?,
                    optional_number(ctx, depth, error_timeout.as_ref(), 0.0)?,
                ))
            })() {
                Ok(limits) => limits,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Wait until", e)?;
                    return Ok(Next::Go);
                }
            };
            let started = Instant::now();
            loop {
                ctx.scoped_time()?;
                match ctx
                    .resolve(condition, depth)
                    .and_then(|v| v.eval())
                    .map(|v| v.as_bool())
                {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(e) => {
                        soft_fail(ctx, &ins.id, "Wait until", e)?;
                        break;
                    }
                }
                if wait_limit_reached(
                    ctx,
                    &ins.id,
                    started,
                    timeout,
                    error_timeout,
                    "Wait until: still false",
                )? {
                    break;
                }
                if sleep_unless_stopped(ctx, CONDITION_POLL_MS * ctx.speed_multiplier) {
                    break;
                }
            }
        }
        InstructionKind::UseCoordinates {
            window,
            pattern,
            by,
        } => {
            let origin = if *window {
                let pattern = ctx.resolve(pattern, depth).and_then(|v| v.eval_text());
                match pattern.and_then(|p| Ok((p, by.parse::<crate::window::MatchBy>()?))) {
                    Ok(origin) => Some(origin),
                    Err(e) => {
                        soft_fail(ctx, &ins.id, "Use coordinates", e)?;
                        return Ok(Next::Go);
                    }
                }
            } else {
                None
            };
            crate::screen::set_origin(origin);
        }
        InstructionKind::WaitForApp {
            pattern,
            running,
            timeout,
        } => {
            let setup = (|| {
                let pattern = ctx.resolve(pattern, depth)?.eval_text()?;
                Ok::<_, String>((pattern, optional_number(ctx, depth, timeout.as_ref(), 0.0)?))
            })();
            let (pattern, timeout) = match setup {
                Ok(setup) => setup,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Wait for app", e)?;
                    return Ok(Next::Go);
                }
            };
            let message = if *running {
                "Wait for app: not running"
            } else {
                "Wait for app: still running"
            };
            let started = Instant::now();
            loop {
                match crate::system::app_running(&pattern) {
                    Ok(now) if now == *running => break,
                    Ok(_) => {}
                    Err(e) => {
                        soft_fail(ctx, &ins.id, "Wait for app", e)?;
                        break;
                    }
                }
                if wait_limit_reached(ctx, &ins.id, started, 0.0, timeout, message)? {
                    break;
                }
                if sleep_unless_stopped(ctx, APP_POLL_MS * ctx.speed_multiplier) {
                    return Ok(Next::Stop);
                }
            }
        }
        InstructionKind::WaitForClipboard { timeout } => {
            let timeout = match optional_number(ctx, depth, timeout.as_ref(), 0.0) {
                Ok(timeout) => timeout,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Wait for clipboard", e)?;
                    return Ok(Next::Go);
                }
            };
            let before = crate::clipboard::fingerprint();
            let started = Instant::now();
            while crate::clipboard::fingerprint() == before {
                if wait_limit_reached(
                    ctx,
                    &ins.id,
                    started,
                    0.0,
                    timeout,
                    "Wait for clipboard: unchanged",
                )? {
                    break;
                }
                if sleep_unless_stopped(ctx, CLIPBOARD_POLL_MS * ctx.speed_multiplier) {
                    return Ok(Next::Stop);
                }
            }
        }
        InstructionKind::ReadKeys {
            name,
            end_keys,
            count,
            timeout,
        } => {
            let setup = (|| {
                let ends = ctx.resolve(end_keys, depth)?.eval_text()?;
                let ends: Vec<_> = ends
                    .split(',')
                    .map(crate::input::key_names::parse_trigger_combo)
                    .filter(|combo| !combo.is_empty())
                    .collect();
                let count = optional_number(ctx, depth, count.as_ref(), 0.0)?;
                let timeout = optional_number(ctx, depth, timeout.as_ref(), 0.0)?;
                if ends.is_empty() && count <= 0.0 && timeout <= 0.0 {
                    return Err("give an end key, a number of characters or a time limit".into());
                }
                Ok::<_, String>((ends, count, timeout))
            })();
            let (ends, count, timeout) = match setup {
                Ok(setup) => setup,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Read typing", e)?;
                    return Ok(Next::Go);
                }
            };
            let keys = crate::recording::subscribe_key_events();
            let mut buffer = crate::input::typed::TypedBuffer::default();
            let mut text = String::new();
            let mut held: Vec<MacroKey> = Vec::new();
            let started = Instant::now();
            loop {
                if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
                    return Ok(Next::Stop);
                }
                if count > 0.0 && text.chars().count() as f64 >= count {
                    break;
                }
                let left = if timeout > 0.0 {
                    let left =
                        timeout / ctx.speed_multiplier - started.elapsed().as_secs_f64() * 1000.0;
                    if left <= 0.0 {
                        break;
                    }
                    left
                } else {
                    f64::MAX
                };
                let wait = STOP_POLL_INTERVAL.min(Duration::from_secs_f64(left / 1000.0));
                let Ok(event) = keys.recv_timeout(wait) else {
                    continue;
                };
                // Held keys come from the events, so a quick tap still counts.
                held.retain(|k| *k != event.key);
                if event.pressed {
                    held.push(event.key.clone());
                    let ended = ends.iter().any(|combo| {
                        combo.last().is_some_and(|last| last.matches(&event.key))
                            && crate::input::key_names::combo_held(combo, &held, true)
                    });
                    if ended {
                        break;
                    }
                }
                if event.pressed && matches!(event.key, MacroKey::Backspace) {
                    text.pop();
                } else if buffer.key(&event.key, event.pressed)
                    && let Some(c) = buffer.text().chars().last()
                {
                    text.push(c);
                }
            }
            set_variable(ctx, name, Evaluated::Text(text));
        }
        InstructionKind::WaitForKey {
            key,
            pressed,
            timeout,
        } => {
            let setup = (|| {
                let text = ctx.resolve(key, depth)?.eval_text()?;
                let combo = crate::input::key_names::parse_trigger_combo(&text);
                if combo.is_empty() {
                    return Err(format!("no key in '{text}'"));
                }
                Ok((combo, optional_number(ctx, depth, timeout.as_ref(), 0.0)?))
            })();
            let (combo, timeout) = match setup {
                Ok(setup) => setup,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Wait for key", e)?;
                    return Ok(Next::Go);
                }
            };
            let message = if *pressed {
                "Wait for key: not pressed"
            } else {
                "Wait for key: still held"
            };
            let started = Instant::now();
            while crate::recording::key_rules::combo_is_held(&combo) != *pressed {
                if wait_limit_reached(ctx, &ins.id, started, 0.0, timeout, message)? {
                    break;
                }
                // Short polls, so a quick tap isn't missed between them.
                if sleep_unless_stopped(ctx, KEY_POLL_MS * ctx.speed_multiplier) {
                    return Ok(Next::Stop);
                }
            }
        }
        InstructionKind::CallBlock {
            block_id,
            args,
            branches,
        } => {
            let evaluated_args = args
                .iter()
                .map(|arg| ctx.resolve(arg, depth)?.eval())
                .collect::<Result<Vec<_>, _>>();
            let evaluated_args = match evaluated_args {
                Ok(values) => values,
                Err(e) => {
                    soft_fail(ctx, &ins.id, &format!("Call to '{block_id}'"), e)?;
                    return Ok(Next::Go);
                }
            };
            // A non-reporter (`Normal`/`Ending`) block's body normally
            // has no `Return`; if one sneaks in, it just ends the call
            // early.
            #[cfg(all(test, blockwork_nested_trace_proof))]
            let _caller = super::trace_proof::enter_call(&ins.id);
            #[cfg(blockwork_run_trace)]
            if let Some(trace) = &mut ctx.trace {
                trace.push_caller(&ins.id);
            }
            let result = call_block(block_id, evaluated_args, branches.clone(), ctx, depth + 1);
            #[cfg(blockwork_run_trace)]
            if let Some(trace) = &mut ctx.trace {
                trace.pop_caller();
            }
            let _ = result?;
        }
        InstructionKind::RunBranch(name) => {
            if let Some(body) = ctx.branch_env.get(name).cloned() {
                let flow = run_block(&body, ctx, depth)?;
                if flow != Flow::Normal {
                    return Ok(Next::Exit(flow));
                }
            }
        }
        InstructionKind::If { condition, body } => {
            match ctx.resolve(condition, depth).and_then(|v| v.eval()) {
                Ok(cond) => {
                    if cond.as_bool() {
                        let flow = run_block(body, ctx, depth)?;
                        if flow != Flow::Normal {
                            return Ok(Next::Exit(flow));
                        }
                    }
                }
                Err(e) => soft_fail(ctx, &ins.id, "If", e)?,
            }
        }
        InstructionKind::IfElse {
            condition,
            then_body,
            else_body,
        } => match ctx.resolve(condition, depth).and_then(|v| v.eval()) {
            Ok(cond) => {
                let branch = if cond.as_bool() { then_body } else { else_body };
                let flow = run_block(branch, ctx, depth)?;
                if flow != Flow::Normal {
                    return Ok(Next::Exit(flow));
                }
            }
            Err(e) => soft_fail(ctx, &ins.id, "If else", e)?,
        },
        InstructionKind::Repeat { count, body } => {
            let n = match ctx.resolve(count, depth).and_then(|v| v.eval_number()) {
                Ok(v) => v,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Repeat", e)?;
                    return Ok(Next::Go);
                }
            };
            let n = n.max(0.0).round() as u64;
            let mut iterations = 0;
            for _ in 0..n {
                if let Some(flag) = &ctx.stop_flag
                    && stop_requested(flag)
                {
                    break;
                }
                if loop_limit_hit(ctx, &ins.id, &mut iterations)? {
                    break;
                }
                match run_block(body, ctx, depth)? {
                    Flow::Normal | Flow::Continue => {}
                    Flow::Break => break,
                    flow @ Flow::Return(_) => return Ok(Next::Exit(flow)),
                }
            }
        }
        InstructionKind::Forever { body } => {
            let mut iterations = 0;
            loop {
                if let Some(flag) = &ctx.stop_flag
                    && stop_requested(flag)
                {
                    break;
                }
                if loop_limit_hit(ctx, &ins.id, &mut iterations)? {
                    break;
                }
                match run_block(body, ctx, depth)? {
                    Flow::Normal | Flow::Continue => {}
                    Flow::Break => break,
                    flow @ Flow::Return(_) => return Ok(Next::Exit(flow)),
                }
            }
        }
        InstructionKind::While { condition, body } => {
            let mut iterations = 0;
            loop {
                if let Some(flag) = &ctx.stop_flag
                    && stop_requested(flag)
                {
                    break;
                }
                match ctx.resolve(condition, depth).and_then(|v| v.eval()) {
                    Ok(cond) => {
                        if !cond.as_bool() {
                            break;
                        }
                    }
                    Err(e) => {
                        soft_fail(ctx, &ins.id, "While", e)?;
                        break;
                    }
                }
                if loop_limit_hit(ctx, &ins.id, &mut iterations)? {
                    break;
                }
                match run_block(body, ctx, depth)? {
                    Flow::Normal | Flow::Continue => {}
                    Flow::Break => break,
                    flow @ Flow::Return(_) => return Ok(Next::Exit(flow)),
                }
            }
        }
        InstructionKind::ForEachItem {
            list,
            variable,
            body,
        } => {
            let items = ctx
                .lists
                .lock()
                .ok()
                .and_then(|lists| lists.get(list).cloned())
                .unwrap_or_default();
            let items = items.iter().map(|item| match item {
                ListItem::Number(n) => Evaluated::Number(*n),
                ListItem::Text(t) => Evaluated::Text(t.clone()),
            });
            return run_each(ins, ctx, depth, variable, body, items.collect());
        }
        InstructionKind::ForEachKey {
            dict,
            variable,
            body,
        } => {
            let keys = ctx
                .dicts
                .lock()
                .ok()
                .and_then(|dicts| dicts.get(dict).cloned())
                .unwrap_or_default();
            let mut seen = std::collections::HashSet::new();
            let keys = keys
                .into_iter()
                .filter(|entry| seen.insert(entry.key.clone()))
                .map(|entry| Evaluated::Text(entry.key));
            return run_each(ins, ctx, depth, variable, body, keys.collect());
        }
        InstructionKind::ForEachPart {
            text,
            separator,
            variable,
            body,
        } => {
            let parts = ctx
                .resolve(text, depth)
                .and_then(|v| v.eval_text())
                .and_then(|text| {
                    Ok(crate::text::split(
                        &text,
                        &ctx.resolve(separator, depth)?.eval_text()?,
                    ))
                });
            match parts {
                Ok(parts) => {
                    let parts = parts.into_iter().map(Evaluated::Text).collect();
                    return run_each(ins, ctx, depth, variable, body, parts);
                }
                Err(e) => soft_fail(ctx, &ins.id, "For each part", e)?,
            }
        }
        InstructionKind::ForEachFile {
            folder,
            variable,
            body,
        } => {
            let paths = ctx
                .resolve(folder, depth)
                .and_then(|v| v.eval_text())
                .and_then(|folder| crate::files::list_paths(&folder));
            match paths {
                Ok(paths) => {
                    let paths = paths.into_iter().map(Evaluated::Text).collect();
                    return run_each(ins, ctx, depth, variable, body, paths);
                }
                Err(e) => soft_fail(ctx, &ins.id, "For each file", e)?,
            }
        }
        _ => unreachable!("run_block only sends flow blocks here"),
    }
    Ok(Next::Go)
}

/// Runs a for-each loop's `body` once per value, with `variable` set to it
/// first. Stops, loop limits and escape/continue work as in `Repeat`.
fn run_each(
    ins: &Instruction,
    ctx: &mut ExecCtx,
    depth: u32,
    variable: &str,
    body: &[Instruction],
    values: Vec<Evaluated>,
) -> Result<Next, String> {
    let mut iterations = 0;
    for value in values {
        if let Some(flag) = &ctx.stop_flag
            && stop_requested(flag)
        {
            break;
        }
        if loop_limit_hit(ctx, &ins.id, &mut iterations)? {
            break;
        }
        if !variable.is_empty()
            && let Ok(mut vars) = ctx.variables.lock()
        {
            vars.insert(variable.to_string(), value);
        }
        match run_block(body, ctx, depth)? {
            Flow::Normal | Flow::Continue => {}
            Flow::Break => break,
            flow @ Flow::Return(_) => return Ok(Next::Exit(flow)),
        }
    }
    Ok(Next::Go)
}

/// Runs a `Wait`. A synced strand adds waits to its backdated schedule.
fn run_wait(
    ins: &Instruction,
    duration: &Value,
    ctx: &mut ExecCtx,
    depth: u32,
    wait_schedule: &mut Option<Instant>,
) -> Result<Next, String> {
    let duration = match ctx.resolve(duration, depth).and_then(|v| v.eval_number()) {
        Ok(v) => v,
        Err(e) => {
            soft_fail(ctx, &ins.id, "Wait", e)?;
            return Ok(Next::Go);
        }
    };
    // Clamped since duration may be an Op::Random node with a
    // negative lower bound; from_secs_f64 panics on negative input.
    let actual = (duration / ctx.speed_multiplier).max(0.0);
    if host_clock::enabled() {
        ctx.host_time_ms += actual;
        let flag = ctx.stop_flag.clone();
        let should_stop = move || flag.as_ref().is_some_and(stop_requested);
        if !host_clock::wait_until(ctx.host_time_ms, &should_stop) {
            return Ok(Next::Stop);
        }
        return Ok(Next::Go);
    }
    let wait_start = wait_schedule.unwrap_or_else(Instant::now);
    let deadline = Duration::try_from_secs_f64(actual / 1000.0)
        .ok()
        .and_then(|duration| wait_start.checked_add(duration))
        .or(ctx.deadline.limit())
        .ok_or("Wait duration is outside the clock range")?;
    if let Some(scheduled) = wait_schedule {
        *scheduled = deadline;
    }
    let deadline = ctx.deadline.within(Deadline::at(deadline)).limit().unwrap();

    if let Some(flag) = &ctx.stop_flag {
        loop {
            if stop_requested(flag) {
                return Ok(Next::Stop);
            }
            ctx.check_controller()
                .inspect_err(|_| ctx.error_block = ins.id.clone())?;
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining = deadline - now;
            if remaining > STOP_POLL_INTERVAL {
                spin_sleeper().sleep(STOP_POLL_INTERVAL);
            } else {
                spin_sleeper().sleep_until(deadline);
                break;
            }
        }
    } else {
        let now = Instant::now();
        if now >= deadline {
            if let Some(scheduled) = wait_schedule {
                *scheduled = now;
            }
        } else {
            spin_sleeper().sleep_until(deadline);
        }
    }
    if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
        return Ok(Next::Stop);
    }
    ctx.scoped_time()?;
    Ok(Next::Go)
}

/// What an `InWindow` block put in place for its body.
enum WindowScope {
    /// A lane into the window; the desktop's focus stays put.
    Background {
        window: crate::window::WindowRef,
        lane: Arc<Mutex<dyn InputBackend>>,
    },
    /// The window was brought to front; input goes through the desktop.
    Front {
        pattern: String,
        by: crate::window::MatchBy,
    },
}

/// Opens a lane into the window, or brings it to front when asked to
/// (`front`) or when a lane isn't possible and `or_front` allows it.
fn in_window(
    ctx: &ExecCtx,
    pattern: &str,
    by: crate::window::MatchBy,
    front: bool,
    or_front: bool,
) -> Result<WindowScope, String> {
    if !front {
        let lane = crate::window::resolve(pattern, by)
            .and_then(|window| Ok((crate::macros::lane::open(&window)?, window)));
        match lane {
            Ok((lane, window)) => {
                let lane: Arc<Mutex<dyn InputBackend>> =
                    Arc::new(Mutex::new(crate::macros::lane::LaneBackend::new(lane)));
                return Ok(WindowScope::Background { window, lane });
            }
            Err(e) if !or_front => return Err(e),
            Err(e) => crate::run_log::info(
                &ctx.source,
                format!("In window: bringing it to front instead ({e})"),
            ),
        }
    }
    crate::window::act(crate::window::Action::Focus, pattern, by)?;
    Ok(WindowScope::Front {
        pattern: pattern.to_string(),
        by,
    })
}

impl WindowScope {
    /// Runs `body` aimed at the window, then puts the strand's input,
    /// origin and screen source back, whatever way the body ended.
    fn run(self, body: &[Instruction], ctx: &mut ExecCtx, depth: u32) -> Result<Flow, String> {
        match self {
            WindowScope::Front { pattern, by } => {
                let saved = crate::screen::swap_origin(Some((pattern, by)));
                let flow = run_block(body, ctx, depth);
                crate::screen::restore_origin(saved);
                flow
            }
            WindowScope::Background { window, lane } => {
                let saved_origin = crate::screen::set_origin_window(window.clone());
                let saved_source = crate::screen::set_capture_source(Some(window));
                let desktop = std::mem::replace(&mut ctx.emulator, lane);
                let outer = ctx.desktop_emulator.replace(Arc::clone(&desktop));
                let unavailable = ctx.input_unavailable.take();
                // The lane lets go of what it holds when it's dropped, so keys
                // pressed inside never reach the desktop's cleanup.
                let (keys, buttons) = (ctx.pressed_keys.len(), ctx.pressed_buttons.len());
                let flow = run_block(body, ctx, depth);
                ctx.pressed_keys.truncate(keys);
                ctx.pressed_buttons.truncate(buttons);
                ctx.input_unavailable = unavailable;
                ctx.desktop_emulator = outer;
                ctx.emulator = desktop;
                crate::screen::set_capture_source(saved_source);
                crate::screen::restore_origin(saved_origin);
                flow
            }
        }
    }
}
