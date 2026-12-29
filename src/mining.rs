use super::*;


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
    running: HashMap<u128,Mode>,
    drops: HashMap<u128,Vec<Batch>>,
    centers: HashMap<u128,Vec<Batch>>,
}

impl Queue {
    pub fn busy(&self, uuid: u128) -> bool {
        self.running.contains_key(&uuid) || self.jobs.contains_key(&uuid)
    }

    pub fn forget(&mut self, uuid: u128) {
        self.centers.remove(&uuid);
        self.jobs.remove(&uuid);
        self.running.remove(&uuid);
        self.drops.remove(&uuid);
    }
    pub fn start(&mut self, p: u128, level: LevelRef, origin: [i32;3], stack: ItemStack, tier: usize) {
        if self.busy(p) {return}
        let radius = Mode::read(&stack).limited(tier).radius;
        if radius == 0 {return}
        self.jobs.insert(p,Task { level,origin,stack,todo:rules::cube(origin,radius),mined:0 });
    }
    pub fn collect(&mut self, p: u128, pos: [i32;3], tool: &ItemStack, tier: usize, drops: &mut Vec<ItemDrop>) {
        if drops.is_empty() {return}
        let mode = self.running.get(&p).copied().unwrap_or_else(|| Mode::read(tool).limited(tier));
        if !mode.furnace && !mode.collect {return}
        let target = if self.running.contains_key(&p) {&mut self.drops} else {&mut self.centers};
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
    let uuid = p.uuid();
    let Some(batches) = q.lock().unwrap().centers.remove(&uuid) else {return};
    let Some(level) = p.level(h) else {
        q.lock().unwrap().centers.insert(uuid,batches);
        return
    };
    let mut furnace = Furnace::new(h,p,level);
    for batch in batches {
        let pos = batch.pos;
        let collect = batch.mode.collect;
        let mut items = Vec::new();
        furnace.process(h,level,batch,&mut items);
        deliver(h,p,level,pos,items,collect);
    }
    furnace.finish(h,p);
}

// Scope both misses and matches to one batch. The next tick sees recipe reloads.
struct Furnace {
    kind: Option<Identifier>,
    seed: u64,
    xp: u32,
    cache: Vec<(ItemStack,Option<(ItemStack,u32,f32)>)>,
}

impl Furnace {
    fn new(h: &dyn Host, p: PlayerRef, level: LevelRef) -> Self {
        Self {
            kind: Identifier::parse("minecraft:smelting").ok(),
            seed: level.game_time(h).unwrap_or_default() as u64 ^ p.uuid() as u64,
            xp: 0, cache: Vec::new(),
        }
    }

    fn lookup(&mut self,h: &dyn Host, level: LevelRef, stack: &ItemStack) -> Option<(ItemStack,u32,f32)> {
        let mut one = stack.clone();
        one.set_count(1).ok()?;
        if let Some((_,found)) = self.cache.iter().find(|(key,_)| *key==one) {
            return found.clone()
        }
        let recipe = level.recipe_for(h,self.kind.as_ref()?,&RecipeInput::Single(one.clone())).ok()?;
        let found = recipe.and_then(|recipe| {
            let limit = h.max_stack_size(recipe.output.item()).filter(|n|*n>0)?;
            Some((recipe.output,limit,recipe.experience))
        });
        if self.cache.len()<64 {self.cache.push((one,found.clone()));}
        found
    }

    fn finish(self,h:&mut dyn ServerHost,p:PlayerRef) {
        if self.xp>0 {let _ = p.give_experience_points(h,self.xp);}
    }

    fn process(&mut self,h:&dyn Host,level:LevelRef,batch:Batch,out:&mut Vec<ItemStack>) {
        if !batch.mode.furnace {out.extend(batch.items);return}
        let mut seed = self.seed;
        for axis in batch.pos {seed = seed.rotate_left(21) ^ axis as u64;}
        for stack in batch.items {
            let Some((mut result,max,experience)) = self.lookup(h,level,&stack)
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
                self.xp = self.xp.saturating_add((experience * units as f32) as u32);
            }
        }
    }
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

    let mut collected = Vec::new();
    let mode = Mode::read(&job.stack).limited(tier);
    q.lock().unwrap().running.insert(uuid,mode);
    let mut work = 0;
    while work < rules::BUDGET {
        if tier==2 && mining_tool(h,p).is_none_or(|v|v.item()!=job.stack.item()) {
            job.todo.clear();
            break
        }
        let Some(pos) = job.todo.pop() else {break};
        work += 1;
        if !job.level.is_loaded(h,pos) {continue}
        let Some(st) = job.level.block_state(h,pos) else {continue};
        if mode.dry && h.state_fluid_state(st).is_some_and(|fluid|fluid.amount>0) {continue}
        let id = st.block().id(h);
        if matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"|
            "minecraft:water"|"minecraft:lava"|"minecraft:fire"|"minecraft:soul_fire")
            || (id!="minecraft:spawner" && h.block_entity(job.level,pos).is_some())
            || !rules::can_mine(&id,h.block_states().destroy_speed(st)) {continue}
        work += rules::mining_cost(mode.furnace,mode.collect);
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
    if !drops.is_empty() {
        let mut furnace = Furnace::new(h,p,job.level);
        for batch in drops {furnace.process(h,job.level,batch,&mut collected);}
        furnace.finish(h,p);
    }
    deliver(h,p,job.level,job.origin,collected,mode.collect);
    if job.todo.is_empty() {
        let _ = p.action_bar(h,Text::translate("loli.mined",vec![Text::literal(job.mined.to_string())]));
    } else {
        q.lock().unwrap().jobs.insert(uuid,job);
    }
}
