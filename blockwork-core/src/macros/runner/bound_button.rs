use super::control::Next;
use super::*;

#[cfg(target_os = "linux")]
pub(super) fn run(
    ins: &Instruction,
    selector: &Value,
    duration: &Value,
    body: &[Instruction],
    ctx: &mut ExecCtx,
    depth: u32,
) -> Result<Next, String> {
    use crate::accessibility::bound_invoke::{BoundInvoke, Dispatch, Refusal};
    use crate::input::ui::{UiScope, UiSelector};

    let error = |ctx: &mut ExecCtx, detail: String| {
        ctx.error_block = ins.id.clone();
        format!("Invoke bound native button: {detail}")
    };
    let info = |ctx: &ExecCtx, message| crate::run_log::block_info(&ctx.source, &ins.id, message);

    let selector = ctx
        .resolve(selector, depth)
        .and_then(|value| UiSelector::parse(&value.eval_text()?))
        .map_err(|detail| error(ctx, detail))?;
    if selector.scope != UiScope::Window
        || selector.app.is_empty()
        || selector.name.is_empty()
        || !selector.id.is_empty()
        || !matches!(selector.role.as_str(), "" | "push button")
    {
        return Err(error(
            ctx,
            "Use exact app, window and button names with Window scope".into(),
        ));
    }
    let duration = ctx
        .resolve(duration, depth)
        .and_then(|value| value.eval_number())
        .map_err(|detail| error(ctx, detail))?;
    if !(1.0..=5000.0).contains(&duration) {
        return Err(error(ctx, "Use a binding lifetime of 1 to 5,000 ms".into()));
    }
    if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
        return Ok(Next::Stop);
    }
    let bound = BoundInvoke::bind(
        &selector.app,
        &selector.window,
        &selector.name,
        atspi::Role::Button,
        Instant::now() + Duration::from_secs_f64(duration / 1000.0),
    )
    .map_err(|reason| {
        let detail = serde_json::json!(reason);
        info(ctx, format!("Native button bind refused: {detail}"));
        error(ctx, reason.to_string())
    })?;
    let identity = serde_json::json!(bound.identity());
    info(ctx, format!("Native button bound: {identity}"));

    ctx.try_depth += 1;
    let flow = run_block(body, ctx, depth);
    ctx.try_depth -= 1;
    match flow? {
        Flow::Normal => {}
        flow => return Ok(Next::Exit(flow)),
    }
    if ctx.stop_flag.as_ref().is_some_and(stop_requested) {
        return Ok(Next::Stop);
    }

    info(ctx, "Invoking bound native button".into());
    let dispatch = bound.invoke(|| ctx.stop_flag.as_ref().is_some_and(stop_requested));
    let detail = serde_json::json!(dispatch);
    info(ctx, format!("Native button dispatch: {detail}"));
    match dispatch {
        Dispatch::NotSent(Refusal::Cancelled) => Ok(Next::Stop),
        Dispatch::NotSent(reason) => Err(error(ctx, format!("Action not sent. {reason}"))),
        // Leave authored reconciliation reachable following any dispatch.
        Dispatch::ProtocolReply(_) | Dispatch::ReplyUnknown(_) => Ok(Next::Go),
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) fn run(
    ins: &Instruction,
    _selector: &Value,
    _duration: &Value,
    _body: &[Instruction],
    ctx: &mut ExecCtx,
    _depth: u32,
) -> Result<Next, String> {
    ctx.error_block = ins.id.clone();
    Err("Invoke bound native button requires Linux AT-SPI".into())
}
