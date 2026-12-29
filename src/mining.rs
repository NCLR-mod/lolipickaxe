use super::*;
use std::collections::HashSet;

pub struct Task {
    level: LevelRef,
    origin: [i32;3],
    stack: ItemStack,
    todo: Vec<[i32;3]>,
    mined: usize,
}

#[derive(Default)]
pub struct Queue {
    jobs: HashMap<u128,Task>,
    running: HashSet<u128>,
    drops: HashMap<u128,Vec<Batch>>,
    centers: HashMap<u128,Vec<Batch>>,
}

impl Queue {
    pub fn forget(&mut self, uuid: u128) {
        self.centers.remove(&uuid);
        self.jobs.remove(&uuid);
        self.running.remove(&uuid);
        self.drops.remove(&uuid);
    }
    pub fn start(&mut self, p: u128, level: LevelRef, origin: [i32;3], stack: ItemStack, tier: usize) {
        if self.running.contains(&p) || self.jobs.contains_key(&p) {return}
        let radius = Mode::read(&stack).limited(tier).radius;
        if radius == 0 {return}
        self.jobs.insert(p,Task { level,origin,stack,todo:rules::cube(origin,radius),mined:0 });
    }
    pub fn collect(&mut self, p: u128, pos: [i32;3], mode: Mode, drops: &mut Vec<ItemDrop>) {
        if drops.is_empty() || (!mode.furnace && !mode.collect) {return}
        let target = if self.running.contains(&p) {&mut self.drops} else {&mut self.centers};
        target.entry(p).or_default().push(Batch {
            pos, mode, items:drops.drain(..).map(|d|d.stack).collect()
        });
    }
}

// PlayerRef::destroy_block refuses bedrock. Only substitute its missing loot
// after the server confirms that the target was removed.
pub fn bedrock(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, pos: [i32;3]) -> Option<ItemStack> {
    if p.game_mode(h) != Some(GameMode::Survival) || p.level(h) != Some(level) || held(h,p).is_none()
        || p.may_build(h) != Some(true) || p.may_interact(h,pos) != Some(true)
        || !level.is_loaded(h,pos) || level.block_state(h,pos)?.block().id(h) != rules::BEDROCK {
        return None
    }
    let stack = ItemStack::new(h.item_key(&Identifier::parse(rules::BEDROCK).ok()?)?,1)?;
    level.destroy_block(h,pos,false,None,false).ok()??;
    Some(stack)
}

struct Batch {
    pos: [i32;3],
    mode: Mode,
    items: Vec<ItemStack>,
}

// The block drop callback has a read-only level view. Resolve recipes on the
// next player tick for the center, or immediately after each area batch.
pub fn flush(q: &Mutex<Queue>, h: &mut dyn ServerHost, p: PlayerRef) {
    let Some(level) = p.level(h) else {return};
    let batches = q.lock().unwrap().centers.remove(&p.uuid()).unwrap_or_default();
    for batch in batches {
        let pos = batch.pos;
        let collect = batch.mode.collect;
        let mut items = Vec::new();
        process(h,p,level,batch,&mut items);
        deliver(h,p,level,pos,items,collect);
    }
}

fn process(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, batch: Batch, out: &mut Vec<ItemStack>) {
    let Ok(kind) = Identifier::parse("minecraft:smelting") else {out.extend(batch.items);return};
    let mut seed = level.game_time(h).unwrap_or_default() as u64 ^ p.uuid() as u64;
    for axis in batch.pos {seed = seed.rotate_left(21) ^ axis as u64;}
    let mut xp = 0u32;
    for stack in batch.items {
        if !batch.mode.furnace {out.push(stack);continue}
        let mut one = stack.clone();
        let _ = one.set_count(1);
        let Some(recipe) = level.recipe_for(h,&kind,&RecipeInput::Single(one)).ok().flatten()
            else {out.push(stack);continue};
        let mut result = recipe.output;
        let Some(max) = h.max_stack_size(result.item()).filter(|n|*n>0)
            else {out.push(stack);continue};
        seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let Some((units,mut left)) = rules::furnace_yield(
            stack.count(),result.count(),rules::furnace_roll(seed,batch.mode.amplify),max
        ) else {out.push(stack);continue};
        let start = out.len();
        while left>0 {
            let take = left.min(max);
            if result.set_count(take).is_err() {break}
            out.push(result.clone());
            left -= take;
        }
        if left>0 {
            out.truncate(start);
            out.push(stack);
        } else {
            xp = xp.saturating_add((recipe.experience * units as f32) as u32);
        }
    }
    if xp>0 {let _ = p.give_experience_points(h,xp);}
}

pub fn deliver(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, origin: [i32;3], drops: Vec<ItemStack>, collect: bool) {
    if drops.is_empty() {return}
    let mut drops = drops;
    if collect {
        let excluded = mining_tool(h,p).map(|tool|control::exclusions(&tool)).unwrap_or_default();
        if !excluded.is_empty() {
            drops.retain(|stack| {
                let id = stack.item().id(h);
                if !excluded.contains_key(&id.as_str().into()) {return true}
                level.pop_resource(h,origin,stack.clone()).is_err()
            });
        }
        if vault::gather(h,p,&drops).is_ok() {return}
    }
    for stack in drops {
        if !collect || p.give_stack(h,stack.clone()).is_err() {
            let _ = level.pop_resource(h,origin,stack);
        }
    }
}

pub fn run(q: &Mutex<Queue>, h: &mut dyn ServerHost, p: PlayerRef) {
    let uuid = p.uuid();
    let Some(mut job) = q.lock().unwrap().jobs.remove(&uuid) else {return};
    let Some(current) = mining_tool(h,p) else {return};
    let tier = rules::tier(&job.stack.item().id(h));
    // The center break can debit durability after the break hook snapshots the pick.
    if tier==2 {job.stack.set_damage(current.damage());}
    if p.level(h)!=Some(job.level) || p.game_mode(h)!=Some(GameMode::Survival)
        || p.may_build(h)!=Some(true) || current!=job.stack
        || !p.entity().eye_position(h).is_some_and(|at| rules::inside(at,
            job.origin.map(|x| f64::from(x)+0.5),rules::SWEEP+1.)) {return}
    // Do not hold the lock while the host dispatches nested break/drop hooks.
    q.lock().unwrap().running.insert(uuid);
    let mut collected = Vec::new();
    let mode = Mode::read(&job.stack).limited(tier);
    for _ in 0..rules::BUDGET {
        if tier==2 && mining_tool(h,p).is_none_or(|v|v.item()!=job.stack.item()) {
            job.todo.clear();
            break
        }
        let Some(pos) = job.todo.pop() else {break};
        if !job.level.is_loaded(h,pos) {continue}
        let Some(st) = job.level.block_state(h,pos) else {continue};
        if mode.dry && h.state_fluid_state(st).is_some_and(|fluid|fluid.amount>0) {continue}
        let id = st.block().id(h);
        if matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"|
            "minecraft:water"|"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire")
            || (id!="minecraft:spawner" && h.block_entity(job.level,pos).is_some())
            || !rules::can_mine(&id,h.block_states().destroy_speed(st)) {continue}
        if id == rules::BEDROCK {
            if tier<5 {continue}
            if let Some(drop) = bedrock(h,p,job.level,pos) {
                collected.push(drop);
                job.mined += 1;
            }
        } else if p.destroy_block(h,pos,false) {job.mined += 1;}
    }
    let drops = {
        let mut state = q.lock().unwrap();
        state.running.remove(&uuid);
        state.drops.remove(&uuid).unwrap_or_default()
    };
    for batch in drops {process(h,p,job.level,batch,&mut collected);}
    deliver(h,p,job.level,job.origin,collected,mode.collect);
    if job.todo.is_empty() {
        let _ = p.action_bar(h,Text::translate("loli.mined",vec![Text::literal(job.mined.to_string())]));
    } else {
        q.lock().unwrap().jobs.insert(uuid,job);
    }
}
