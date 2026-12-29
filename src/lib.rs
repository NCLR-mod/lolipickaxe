use mod_api::*;
mod rules;
mod control;
mod power;
mod mining;
mod vault;
use control::Mode;
use std::{collections::HashMap,sync::{Mutex,OnceLock}};

fn held(h: &dyn Host, p: PlayerRef) -> Option<ItemStack> {
    h.living(p.entity())?.equipment(h,EquipmentSlot::MainHand)
        .filter(|s| s.item().id(h) == rules::ID)
}

#[derive(Default)]
struct Star {
    key: OnceLock<ItemKey>,
    furnaces: OnceLock<Vec<(ItemKey,ItemKey)>>,
    protected: Mutex<HashMap<u32,u128>>,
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
        let item = r.item_key(rules::ID);
        let _ = self.key.set(item);
        let _ = self.furnaces.set(["minecraft:raw_iron","minecraft:raw_copper",
            "minecraft:raw_gold","minecraft:ancient_debris"].into_iter()
            .map(|raw|(r.item_key(raw),r.item_key(rules::smelt(raw).unwrap()))).collect());
        r.item_part(item, Pick);
    }
    fn player_tick_post(&self, side: HostSide, e: &mut PlayerTickPostEvent) {
        let HostSide::Server(h) = side else {return};
        let p = e.player;
        let id = p.entity().id();
        let Some(key) = self.key.get() else {return};
        let Some(bag) = p.inventory_slots(h) else {return};
        let main = held(h,p);
        let on = main.is_some() || bag.iter().any(|(_,s)| s.item()==*key);
        if !on {
            self.protected.lock().unwrap().remove(&id);
            self.retaliation.lock().unwrap().remove(&id);
            self.queue.lock().unwrap().forget(p.uuid());
            power::flight(h,p,false);
            return
        }
        self.protected.lock().unwrap().insert(id,p.uuid());
        power::flight(h,p,true);
        power::restore(h,p);
        let counter = self.retaliation.lock().unwrap().remove(&id);
        if let Some(ent) = counter.and_then(|i|h.entity(i)) {
            if let (Some(a),Some(b)) = (p.entity().position(h),ent.position(h)) {
                if rules::inside(a,b,64.) {power::strike(h,p,ent);}
            }
        }
        if main.as_ref().is_some_and(|s|Mode::read(s).guard)
            && p.level(h).and_then(|level|level.game_time(h)).is_some_and(|t|t%5==0)
            && p.game_mode(h)!=Some(GameMode::Spectator) {
            power::sweep(h,p,rules::GUARD);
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
    fn entity_leave_level(&self, _: &mut dyn ServerHost, e: &mut EntityLeaveLevelEvent<'_>) {
        if e.kind!="minecraft:player" {return}
        if let Some(uuid) = self.protected.lock().unwrap().remove(&e.entity) {
            self.queue.lock().unwrap().forget(uuid);
        }
        self.retaliation.lock().unwrap().remove(&e.entity);
    }
    fn player_logged_out(&self, _: &mut dyn ServerHost, e: &mut PlayerLoggedOutEvent<'_>) {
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
        if held(h,p).is_none() {return Flow::Continue}
        if let Some(ent) = h.entity(e.entity as u32) {power::strike(h,p,ent);}
        Flow::Cancel
    }
    fn left_click_block(&self, h: &mut dyn ServerHost, e: &mut LeftClickBlockEvent) -> Flow {
        if e.cancelled || e.state.block().id(h) != rules::BEDROCK { return Flow::Continue }
        let Some(p) = h.players().acting_player() else { return Flow::Continue };
        let (Some(tool),Some(level)) = (held(h,p),p.level(h)) else { return Flow::Continue };
        if p.game_mode(h) != Some(GameMode::Survival) { return Flow::Continue }
        if let Some(drop) = mining::bedrock(h,p,level,e.pos) {
            mining::deliver(h,p,level,e.pos,vec![drop]);
            self.queue.lock().unwrap().start(p.uuid(),level,e.pos,tool);
        }
        Flow::Cancel
    }
    fn player_destroyed_block(&self, h: &mut dyn ServerHost, e: &mut PlayerDestroyedBlockEvent) {
        let Some(p) = h.players().acting_player() else {return};
        if p.game_mode(h)!=Some(GameMode::Survival) || e.block_entity.is_some() {return}
        if let (Some(tool),Some(level)) = (held(h,p),p.level(h)) {
            self.queue.lock().unwrap().start(p.uuid(),level,e.pos,tool);
        }
    }
    fn block_drops(&self, _: &dyn LevelHost, e: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(uuid) = e.breaker else {return Flow::Continue};
        if e.cancelled || e.block_entity.is_some() || e.tool.map(|t|t.item()).as_ref()!=self.key.get() {
            return Flow::Continue
        }
        for drop in e.drops.iter_mut() {
            if let Some(item) = self.furnaces.get()
                .and_then(|pairs|pairs.iter().find(|(raw,_)| *raw==drop.stack.item()))
                .and_then(|(_,k)|ItemStack::new(*k,drop.stack.count())) {
                drop.stack = item;
            }
        }
        self.queue.lock().unwrap().collect(uuid,e.drops);
        Flow::Continue
    }
}
struct Pick;
#[mod_api::horizon_part]
impl ItemPart for Pick {
    fn use_item(&self, side: HostSide, e: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        control::activate(side,e.player,e.hand,false)
    }
    fn use_on(&self, side: HostSide, e: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        control::activate(side,e.player,e.hand,true)
    }
    fn tooltip(&self, _: &dyn ClientHost, e: &mut TooltipEvent<'_>) {
        e.lines.push((Mode::read(e.stack).label(),0xffffce69));
        for key in ["loli.guard","loli.use","loli.auto"] {
            e.lines.push((Text::translate(key,vec![]),0xff92e6ff));
        }
    }
    fn damage_item(&self, _: &mut dyn ServerHost, e: &mut DamageItemEvent<'_>) -> Flow {
        e.amount = 0;
        e.break_now = false;
        Flow::Continue
    }
}
