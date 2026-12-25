//! What members' computers call. Each request carries the member's own code.

use crate::db::{Db, Policy, DAY_MS};
use crate::web::{now_ms, App, Reply, Request};
use serde_json::json;
use tempo_core::team::Share;

fn policy_json(policy: &Policy, member: &str) -> serde_json::Value {
    json!({ "team": policy.team, "member": member, "screenshots_per_slot": policy.screenshots_per_slot, "blur": policy.blur })
}

pub fn route(app: &App, request: &Request) -> crate::db::Result<Reply> {
    let token = request.authorization.strip_prefix("Bearer ").unwrap_or_default();
    let mut db = app.db();
    let Some(member) = db.member_for(token)? else {
        return Ok(Reply::text(401, "unknown code"));
    };
    // Only a send ties the code to a computer, so looking at the team's settings first is harmless.
    let sending = request.method == "POST";
    if !db.claim(member, &request.device, sending)? {
        return Ok(Reply::text(409, "this code is in use on another computer"));
    }
    match (request.method.as_str(), request.parts().as_slice()) {
        ("GET", ["api", "me"]) => Ok(Reply::json(&policy_json(&db.policy()?, &name(&db, member)?))),
        ("POST", ["api", "sync"]) => {
            let Ok(share) = serde_json::from_slice::<Share>(&request.body) else {
                return Ok(Reply::text(400, "not a Tempo update"));
            };
            let now = now_ms();
            let length = share.to_ms.saturating_sub(share.from_ms);
            if share.from_ms < 0 || length <= 0 || length > 40 * DAY_MS || share.to_ms > now + DAY_MS {
                return Ok(Reply::text(400, "that time window makes no sense"));
            }
            let need = db.replace(member, &share, now)?;
            Ok(Reply::json(&json!({ "need": need, "policy": policy_json(&db.policy()?, &name(&db, member)?) })))
        }
        ("PUT", ["api", "shot", taken, kind @ ("full" | "thumb")]) => {
            let Ok(taken) = taken.parse::<i64>() else { return Ok(Reply::text(404, "no such picture")) };
            // Only pictures announced in a sync, and only JPEG data.
            if !db.has_shot(member, taken)? {
                return Ok(Reply::text(404, "no such picture"));
            }
            if !request.body.starts_with(&[0xff, 0xd8, 0xff]) {
                return Ok(Reply::text(400, "not a JPEG picture"));
            }
            db.save_picture(member, taken, *kind == "thumb", &request.body)?;
            Ok(Reply::text(200, "stored"))
        }
        _ => Ok(Reply::text(404, "not found")),
    }
}

fn name(db: &Db, member: i64) -> crate::db::Result<String> {
    Ok(db.member(member)?.map(|m| m.name).unwrap_or_default())
}
