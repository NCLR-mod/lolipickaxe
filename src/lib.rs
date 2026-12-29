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
        for &key in &keys {r.item_part(key, Pick);}
        let _ = self.tools.set(keys);
    }
    fn player_tick_post(&self, side: HostSide, e: &mut PlayerTickPostEvent) {
        let HostSide::Server(h) = side else {return};
        let p = e.player;
        // Each shaped recipe has the same resource ID as its output.
        // Run before inventory checks so empty-handed players get the whole route.
        let uuid = p.uuid();
        if !self.recipe_books.lock().unwrap().contains(&uuid)
            && p.award_recipes(h,&rules::TOOLS).is_some() {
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
    fn entity_leave_level(&self, _: &mut dyn ServerHost, e: &mut EntityLeaveLevelEvent<'_>) {
        if e.kind!="minecraft:player" {return}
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
            mining::deliver(h,p,level,e.pos,vec![drop],Mode::read(&tool).collect);
            let tier = rules::tier(&tool.item().id(h));
            self.queue.lock().unwrap().start(p.uuid(),level,e.pos,tool,tier);
        }
        Flow::Cancel
    }
    fn player_destroyed_block(&self, h: &mut dyn ServerHost, e: &mut PlayerDestroyedBlockEvent) {
        let Some(p) = h.players().acting_player() else {return};
        if p.game_mode(h)!=Some(GameMode::Survival) || e.block_entity.is_some() {return}
        // Area breaks trigger this hook recursively. Skip equipment and NBT reads.
        let uuid = p.uuid();
        if self.queue.lock().unwrap().busy(uuid) {return}
        if let (Some(tool),Some(level)) = (mining_tool(h,p),p.level(h)) {
            let tier = rules::tier(&tool.item().id(h));
            self.queue.lock().unwrap().start(p.uuid(),level,e.pos,tool,tier);
        }
    }
    fn block_drops(&self, h: &dyn LevelHost, e: &mut BlockDropsEvent<'_>) -> Flow {
        let Some(uuid) = e.breaker else {return Flow::Continue};
        if e.cancelled {
            return Flow::Continue
        }
        let Some(tool) = e.tool else {return Flow::Continue};
        let Some(index) = self.tools.get().and_then(|keys|keys.iter().position(|k|*k==tool.item())) else {return Flow::Continue};
        let tier = index+1;
        if tier < 3 {return Flow::Continue}
        let block = h.state_block(e.state);
        if e.block_entity.is_some() && block!=Some("minecraft:spawner") {return Flow::Continue}
        let pos = [e.pos.x,e.pos.y,e.pos.z];
        if tier==rules::TOOLS.len() && let Some(bonus) = block.and_then(rules::bonus)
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
