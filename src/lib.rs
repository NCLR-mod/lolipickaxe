use mod_api::*;
mod rules;
mod control;
mod power;
mod mining;
mod vault;
use control::Mode;
use std::{collections::{HashMap,HashSet},sync::{Mutex,OnceLock}};

fn mining_tool(h: &dyn Host, p: PlayerRef) -> Option<ItemStack> {
    h.living(p.entity())?.equipment(h,EquipmentSlot::MainHand)
        .filter(|tool|rules::tier(&tool.item().id(h)) > 0)
}

fn held(h: &dyn Host, p: PlayerRef) -> Option<ItemStack> {
    h.living(p.entity())?.equipment(h,EquipmentSlot::MainHand)
        .filter(|s| s.item().id(h) == rules::ID)
}

#[derive(Default)]
struct Star {
    tools: OnceLock<Vec<ItemKey>>,
    recipe_books: Mutex<HashSet<u128>>,
    bonuses: OnceLock<HashMap<&'static str,ItemKey>>,
    protected: Mutex<HashMap<u32,u128>>,
    // A server-confirmed swing is valid for one target until the next attacker tick.
    duels: Mutex<HashMap<u32,u32>>,
    lethal_hits: Mutex<HashMap<u32,u32>>,
    retaliation: Mutex<HashMap<u32,u32>>,
    queue: Mutex<mining::Queue>,
}
#[mod_api::horizon_mod]
impl Hooks for Star {
    fn item_tooltip(&self, h: &dyn ClientHost, e: &mut ItemTooltipEvent<'_>) {
        if e.stack.item().id(h) != rules::ID || e.stack.components().is_some_and(|c|
            c.as_nbt().contains_key(&"minecraft:custom_name".into())) {
            return;
        }
        let Some((title, _)) = e.lines.first_mut() else { return };
        let Some(name) = h.translate("item.lolipickaxe.loli_pickaxe") else { return };
        let palette = ["light_purple", "aqua", "gold", "yellow", "red", "blue"];
        let phase = (h.millis() / 85) as usize;
        let mut animated = Text::literal("");
        for (index, ch) in name.chars().enumerate() {
            let mut glyph = Text::literal(ch.to_string());
            glyph.style.bold = Some(true);
            glyph.style.color = Some(palette[(phase + index * 2) % palette.len()].into());
            animated = animated.append(glyph);
        }
        *title = animated;
    }
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = self.bonuses.set(rules::BONUSES.iter().map(|&(_,id)|(id,r.item_key(id))).collect());
        let keys: Vec<_> = rules::TOOLS.iter().map(|id| r.item_key(id)).collect();
        // Older saves may still contain the retired IDs. Only the final pick has active hooks.
        r.item_part(*keys.last().unwrap(), Pick);
        let _ = self.tools.set(keys);
    }
    fn player_tick_post(&self, side: HostSide, e: &mut PlayerTickPostEvent) {
        let HostSide::Server(h) = side else {return};
        let p = e.player;
        self.duels.lock().unwrap().remove(&p.entity().id());
        self.lethal_hits.lock().unwrap().remove(&p.entity().id());
        // Unlock the single recipe for new and returning players.
        let uuid = p.uuid();
        if !self.recipe_books.lock().unwrap().contains(&uuid)
            && p.award_recipes(h,&[rules::ID]).is_some() {
            self.recipe_books.lock().unwrap().insert(uuid);
        }
        mining::flush(&self.queue,h,p);
        let id = p.entity().id();
        let Some(key) = self.tools.get().and_then(|keys|keys.last()) else {return};
        let Some(bag) = p.inventory_slots(h) else {return};
        let main = held(h,p);
        let on = main.is_some() || bag.iter().any(|(_,s)| s.item()==*key);
        if !on {
            self.protected.lock().unwrap().remove(&id);
            self.retaliation.lock().unwrap().remove(&id);
            mining::run(&self.queue,h,p);
            power::flight(h,p,false);
            return
        }
        self.protected.lock().unwrap().insert(id,p.uuid());
        power::flight(h,p,true);
        power::restore(h,p);
        let counter = self.retaliation.lock().unwrap().remove(&id);
        if let Some(ent) = counter.and_then(|i|h.entity(i)) {
            if main.as_ref().or_else(||bag.iter().find(|(_,stack)|stack.item()==*key).map(|(_,s)|s))
                .is_some_and(|tool|Mode::read(tool).counter)
                && let (Some(a),Some(b)) = (p.entity().position(h),ent.position(h)) {
                if rules::inside(a,b,64.) {power::strike(h,p,ent);}
            }
        }
        if let Some(mode) = main.as_ref().map(Mode::read)
            && mode.guard && mode.guard_range>0
            && p.level(h).and_then(|level|level.game_time(h)).is_some_and(|t|t%5==0)
            && p.game_mode(h)!=Some(GameMode::Spectator) {
            power::sweep(h,p,f64::from(mode.guard_range));
        }
        mining::run(&self.queue,h,p);
    }
    fn living_incoming_damage(&self, _: &mut dyn LevelRandomHost, e: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        let id = e.entity as u32;
        if e.kind=="minecraft:player" && self.protected.lock().unwrap().contains_key(&id)
            && !matches!(e.source.damage_type,"minecraft:generic_kill"|"minecraft:out_of_world") {
            if e.source.causing >= 0 && e.source.causing as u32 != id {
                self.retaliation.lock().unwrap().insert(id,e.source.causing as u32);
            }
            return Flow::Cancel
        }
        Flow::Continue
    }
    fn living_damage_pre(&self, _: &mut dyn LevelRandomHost, e: &mut LivingDamagePreEvent<'_>) {
        if e.kind!="minecraft:player" || e.source.damage_type!="minecraft:player_attack"
            || e.source.causing!=e.source.direct || e.source.causing<0 {return}
        let attacker = e.source.causing as u32;
        let target = e.entity as u32;
        let marked = self.duels.lock().unwrap().remove(&attacker);
        if rules::direct_hit(marked,target,attacker,e.container.new_damage())
            && !self.protected.lock().unwrap().contains_key(&target) {
            e.container.set_new_damage(1_000_000.);
            self.lethal_hits.lock().unwrap().insert(attacker,target);
        }
    }
    fn living_death(&self, h: &mut dyn ServerHost, e: &mut LivingDeathEvent<'_>) -> Flow {
        if e.kind=="minecraft:player" && e.source.damage_type=="minecraft:player_attack"
            && e.source.causing==e.source.direct && e.source.causing>=0 && !e.cancelled
            && self.lethal_hits.lock().unwrap().remove(&(e.source.causing as u32))==Some(e.entity)
            && let Some(at) = h.entity(e.entity).and_then(|ent|ent.position(h))
            && let Some(level) = h.entity(e.source.causing as u32).and_then(|ent|ent.uuid(h))
                .and_then(|uuid|h.player(uuid)).and_then(|p|p.level(h)) {
            let _ = level.strike_lightning(h,at,true);
        }
        Flow::Continue
    }
    fn entity_leave_level(&self, _: &mut dyn ServerHost, e: &mut EntityLeaveLevelEvent<'_>) {
        if e.kind!="minecraft:player" {return}
        for map in [&self.duels,&self.lethal_hits] {
            map.lock().unwrap().retain(|a,b|*a!=e.entity && *b!=e.entity);
        }
        if let Some(uuid) = self.protected.lock().unwrap().remove(&e.entity) {
            self.queue.lock().unwrap().forget(uuid);
        }
        self.retaliation.lock().unwrap().remove(&e.entity);
    }
    fn player_leaving(&self, h: &mut dyn ServerHost, e: &mut PlayerLeavingEvent<'_>) {
        if let Some(player) = h.player(e.player) {mining::flush(&self.queue,h,player);}
    }
    fn player_logged_out(&self, _: &mut dyn ServerHost, e: &mut PlayerLoggedOutEvent<'_>) {
        self.recipe_books.lock().unwrap().remove(&e.player);
        vault::close(e.player,None);
        self.queue.lock().unwrap().forget(e.player);
        self.protected.lock().unwrap().retain(|_,uuid| *uuid!=e.player);
    }
    fn menu_clicked(&self, h: &mut dyn ServerHost, e: &mut MenuClickedEvent) {
        vault::click(h,e);
    }
    fn menu_closed(&self, _: &mut dyn ServerHost, e: &mut MenuClosedEvent) {
        vault::close(e.uuid,Some(e.window));
    }
    fn attack_entity(&self, h: &mut dyn ServerHost, e: &mut AttackEntityEvent<'_>) -> Flow {
        let Some(p) = h.players().acting_player() else {return Flow::Continue};
        self.duels.lock().unwrap().remove(&p.entity().id());
        if held(h,p).is_none() {return Flow::Continue}
        if e.kind=="minecraft:player" {
            // Let vanilla validate reach, team, PvP and the normal LAN hit.
            let Some(victim) = h.entity(e.entity as u32).and_then(|ent|ent.uuid(h)).and_then(|uuid|h.player(uuid))
                else {return Flow::Continue};
            if p.uuid()!=victim.uuid() && p.can_harm(h,victim)==Some(true)
                && matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure|GameMode::Creative))
                && matches!(victim.game_mode(h),Some(GameMode::Survival|GameMode::Adventure))
                && !self.protected.lock().unwrap().contains_key(&victim.entity().id()) {
                self.duels.lock().unwrap().insert(p.entity().id(),victim.entity().id());
            }
            return Flow::Continue
        }
        // Direct melee uses the normal hit path. Never swallow a failed lookup.
        let Some(ent) = h.entity(e.entity as u32) else {return Flow::Continue};
        let Some(living) = h.living(ent) else {return Flow::Continue};
        if !rules::melee(e.kind,living.owner(h).is_some(),matches!(ent.custom_name(h),Ok(Some(_)))) {
            return Flow::Cancel
        }
        Flow::Continue
    }
    fn break_block(&self,h:&mut dyn ServerHost,e:&mut BreakBlockEvent<'_>) -> Flow {
        if e.cancelled {return Flow::Continue}
        let Some(p) = h.players().acting_player() else {return Flow::Continue};
        let (Some(tool),Some(level)) = (held(h,p),p.level(h)) else {return Flow::Continue};
        if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative)) {return Flow::Continue}
        let Some(state) = level.block_state(h,e.pos) else {return Flow::Continue};
        let id = state.block().id(h);
        if !rules::can_mine(&id,h.block_states().destroy_speed(state))
            || (id!="minecraft:spawner" && h.block_entity(level,e.pos).is_some())
            || p.may_build(h)!=Some(true) || p.may_interact(h,e.pos)!=Some(true) {return Flow::Continue}
        let uuid = p.uuid();
        self.queue.lock().unwrap().start(uuid,level,e.pos,tool,rules::TOOLS.len());
        Flow::Cancel
    }
    fn left_click_block(&self, h: &mut dyn ServerHost, e: &mut LeftClickBlockEvent) -> Flow {
        if e.cancelled { return Flow::Continue }
        let Some(p) = h.players().acting_player() else { return Flow::Continue };
        let (Some(tool),Some(level)) = (held(h,p),p.level(h)) else { return Flow::Continue };
        if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative)) { return Flow::Continue }
        let id = e.state.block().id(h);
        if !rules::can_mine(&id,h.block_states().destroy_speed(e.state))
            || h.block_entity(level,e.pos).is_some() && id!="minecraft:spawner"
            || p.may_build(h)!=Some(true) || p.may_interact(h,e.pos)!=Some(true) {
            return Flow::Continue
        }
        let uuid = p.uuid();
        self.queue.lock().unwrap().start(uuid,level,e.pos,tool,rules::TOOLS.len());
        Flow::Cancel
    }
    fn block_drops(&self, h: &dyn LevelHost, e: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(uuid) = e.breaker else {return Flow::Continue};
        if e.cancelled {
            return Flow::Continue
        }
        let Some(tool) = e.tool else {return Flow::Continue};
        let Some(index) = self.tools.get().and_then(|keys|keys.iter().position(|k|*k==tool.item())) else {return Flow::Continue};
        let tier = index+1;
        if tier != rules::TOOLS.len() {return Flow::Continue}
        let block = h.state_block(e.state);
        if e.block_entity.is_some() && block!=Some("minecraft:spawner") {return Flow::Continue}
        let pos = [e.pos.x,e.pos.y,e.pos.z];
        if let Some(bonus) = block.and_then(rules::bonus)
            .and_then(|id|self.bonuses.get()?.get(id))
            .and_then(|key|ItemStack::new(*key,1)) {
            e.drops.push(ItemDrop::new(bonus,pos.map(|n|f64::from(n)+0.5),[0.;3],10));
        }
        self.queue.lock().unwrap().collect(uuid,pos,tool,tier,e.drops);
        Flow::Continue
    }
}
struct Pick;
#[mod_api::horizon_part]
impl ItemPart for Pick {
    // The host calls this on a confirmed item hit. Keep PvP on the normal damage path.
    fn hurt_enemy(&self, h: &mut dyn ServerHost, e: &mut HurtEnemyEvent<'_>) {
        if e.kind=="minecraft:player" || e.stack.item().id(h)!=rules::ID {return}
        let Some(p) = h.players().acting_player() else {return};
        let Some(ent) = h.entity(e.entity) else {return};
        let Some(living) = h.living(ent) else {return};
        if !rules::melee(e.kind,living.owner(h).is_some(),matches!(ent.custom_name(h),Ok(Some(_))))
            || !living.health(h).is_some_and(|hp|hp>0.) {return}
        let source = Some(p.entity());
        let _ = ent.hurt(h,"minecraft:player_attack",1_000_000.,source,source);
    }
    fn use_item(&self, side: HostSide, e: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        control::activate(side,e.player,e.hand,false,e.stack)
    }
    fn use_on(&self, side: HostSide, e: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        control::activate(side,e.player,e.hand,true,e.stack)
    }
    fn tooltip(&self, h: &dyn ClientHost, e: &mut TooltipEvent<'_>) {
        let tier = rules::tier(&e.stack.item().id(h));
        e.lines.push((Text::translate(format!("loli.stage{tier}"),vec![]),0xffffce69));
        if tier>1 {
            let mode = Mode::read(e.stack).limited(tier);
            e.lines.push((mode.label(),0xffffce69));
        }
        if tier<rules::TOOLS.len() {
            e.lines.push((Text::translate(format!("loli.next_tier{tier}"),vec![]),0xff92e6ff));
            return
        }
        for key in ["loli.guard","loli.use","loli.auto"] {
            e.lines.push((Text::translate(key,vec![]),0xff92e6ff));
        }
    }
    fn damage_item(&self, h: &mut dyn ServerHost, e: &mut DamageItemEvent<'_>) -> Flow {
        if rules::tier(&e.stack.item().id(h))<3 {return Flow::Continue}
        e.amount = 0;
        e.break_now = false;
        Flow::Continue
    }
}
