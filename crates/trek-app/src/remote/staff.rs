//! The staff (Bots › Staff) for who asks of it through [`tr::HostRequest`], which is Muse: through
//! the same workspace calls the page makes.

use crate::workspace::{ThreadState, Workspace};
use gpui_kit::Context;
use trek_core::bots::Platform;
use trek_core::staff::bus::{ALL, Member, ROLES, Request, Stage, Task};
use trek_remote as tr;

fn gone() -> tr::HostError {
    tr::HostError::not_found("That request of the staff's is over.")
}

impl Workspace {
    pub(super) fn remote_staff(&mut self, cx: &mut Context<Self>) -> tr::StaffInfo {
        self.bots_ensure(cx);
        let staff = self.staff();
        let name = |id: &str| (self.bot(id)).map_or_else(|| "A bot".into(), |b| b.name.clone());
        let member = |m: &Member| {
            let bot = self.bot(&m.bot)?;
            Some(tr::StaffMember {
                bot_id: m.bot.clone(),
                name: bot.name.clone(),
                role: m.role.clone(),
                money: bot.trek.as_ref().map(|_| self.staff_money(&m.bot)),
                paused: bot.paused,
                over: self.staff_over(&m.bot).is_some(),
            })
        };
        let asks = |r: &Request, t: &Task| {
            (r.threads.get(&t.to))
                .is_some_and(|id| self.thread_state(id) == ThreadState::NeedsApproval)
        };
        let part = |r: &Request, t: &Task| tr::StaffPart {
            id: t.id.clone(),
            to: name(&t.to),
            text: t.text.clone(),
            state: match &t.stage {
                Stage::Waiting if Self::staff_asks(t.held.as_deref()) => tr::PartState::NeedsYes,
                Stage::Waiting => tr::PartState::Waiting,
                Stage::Sent if asks(r, t) => tr::PartState::Asks,
                Stage::Sent => tr::PartState::Working,
                Stage::Answered => tr::PartState::Answered,
                Stage::Failed(_) => tr::PartState::Failed,
            },
        };
        let work = |r: &Request| tr::StaffWork {
            id: r.id.clone(),
            at: r.at,
            text: r.text.clone(),
            muse: r.muse,
            state: match (r.open(), r.cut_off, r.report.trim().is_empty()) {
                (true, true, _) => tr::StaffState::CutOff,
                (true, false, _) => tr::StaffState::Working,
                (false, _, false) => tr::StaffState::Reported,
                (false, _, true) => tr::StaffState::Ended,
            },
            parts: r.tasks.iter().map(|t| part(r, t)).collect(),
            report: r.report.clone(),
        };
        tr::StaffInfo {
            lead: staff.lead.clone(),
            members: staff.members.iter().filter_map(member).collect(),
            paused: staff.paused,
            money: self.staff_money(ALL),
            // A digest quotes strangers, and is the owner's alone: Muse has no part in it.
            requests: (staff.requests.iter().rev())
                .filter(|r| r.digest.is_none())
                .map(work)
                .collect(),
            others: (self.bots.bots.iter())
                .filter(|b| b.platform != Platform::Muse && !staff.has(&b.id))
                .filter(|b| self.staff_cant_join(b).is_none())
                .map(|b| b.name.clone())
                .collect(),
            roles: ROLES.iter().map(|r| r.to_string()).collect(),
        }
    }

    pub(super) fn remote_staff_action(
        &mut self,
        req: tr::StaffActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::StaffInfo> {
        use tr::StaffActionRequest as S;
        self.bots_ensure(cx);
        let open = |ws: &Self, id: &str| match ws.staff().request(id) {
            Some(r) if r.open() && r.digest.is_none() => Ok(r.clone()),
            _ => Err(gone()),
        };
        match req {
            S::Set { lead, members } => {
                let members = (members.into_iter())
                    .map(|m| Member {
                        bot: m.bot_id,
                        role: m.role,
                    })
                    .collect();
                self.staff_set(&lead, members, cx)
                    .map_err(tr::HostError::other)?;
            }
            S::Pause => self.staff_pause(true, cx),
            S::Resume => self.staff_pause(false, cx),
            S::AllowMore { bot_id } => {
                if let Some(id) = &bot_id
                    && !self.staff().has(id)
                {
                    return Err(tr::HostError::not_found("That bot isn't on the staff."));
                }
                self.staff_raise(bot_id.as_deref().unwrap_or(ALL), cx);
            }
            S::Ask { text } => {
                self.staff_ask(&text, cx).map_err(tr::HostError::other)?;
            }
            S::Stop { request_id } => {
                open(self, &request_id)?;
                self.staff_stop(&request_id, cx);
            }
            S::GoOn { request_id } => {
                if !open(self, &request_id)?.cut_off {
                    return Err(tr::HostError::conflict("It's under way already."));
                }
                self.staff_go_on(&request_id, cx);
            }
            S::Answer {
                request_id,
                part_id,
                allow,
            } => {
                let r = open(self, &request_id)?;
                let asks = (r.task(&part_id)).is_some_and(|t| {
                    t.stage == Stage::Waiting && Self::staff_asks(t.held.as_deref())
                });
                if !asks {
                    return Err(tr::HostError::conflict("That part waits for no answer."));
                }
                self.staff_allow(&request_id, &part_id, allow, cx);
            }
            S::Skip {
                request_id,
                part_id,
            } => {
                let r = open(self, &request_id)?;
                if r.task(&part_id).is_none_or(|t| t.stage != Stage::Sent) {
                    return Err(tr::HostError::conflict("Nobody is working on that part."));
                }
                self.staff_skip(&request_id, &part_id, cx);
            }
        }
        Ok(self.remote_staff(cx))
    }
}
