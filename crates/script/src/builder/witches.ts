// For Night Witches, alone or with a few strong troops. The hero lands first and draws the fire,
// everyone else follows on five calm places, so no Multi Mortar hits all of them at once. The
// swarm of bats comes early, but waits while a Roaster would burn it.
const TURNS = [0, 0.35, -0.35, 0.7, -0.7]; // where to land, turned from the calmest place, in radians
const CLOSE = 10; // tiles from which on a defense doesn't matter
const MORTAR = 1; // how much worse a place is if a Multi Mortar reaches it
const ROASTER = 1; // the same for a Roaster
const BURN = 2; // tiles around a Roaster's reach where the swarm waits
const LATE = 15; // seconds after landing until the others use what works only once
const LAST = 25; // seconds before the end when nothing waits any longer

const WITCH = "Night Witch";
/** How much worse than others these are. */
const WORSE: Partial<Record<string, number>> = {
  "Giant Cannon": 1.5,
  "Mega Tesla": 1.5,
  "X-Bow": 1.5,
  "Lava Launcher": 1.5,
  Roaster: 1.5,
  "Guard Post": 0.5,
};

const { buildings, defenses, edge } = battle;
const middle = {
  x: buildings.reduce((sum, one) => sum + one.x, 0) / buildings.length,
  y: buildings.reduce((sum, one) => sum + one.y, 0) / buildings.length,
};
const angle = ({ x, y }: Place) => Math.atan2(y - middle.y, x - middle.x);

const danger = (at: Place) => {
  let sum = 0;
  for (const one of defenses) {
    const far = distance(one, at);
    sum += (WORSE[one.name] ?? 1) * Math.max(0, 1 - (far - one.size / 2) / CLOSE);
    // It can't shoot at what's close to it.
    if (one.name === "Multi Mortar" && far > 4 && far < one.range) sum += MORTAR;
    if (one.name === "Roaster" && far < one.range) sum += ROASTER;
  }
  return sum;
};
const dangers = edge.map(danger);
const start = edge[dangers.indexOf(Math.min(...dangers))];

/** The place of the edge that's turned from the start. */
const turned = (by: number) => {
  const off = (at: Place) => Math.abs(Math.sin((angle(at) - angle(start) - by) / 2));
  return edge.reduce((best, at) => (off(at) < off(best) ? at : best));
};
const places = TURNS.map(turned);

// The hero is the first of them.
const landed = new Map<number, number>();
battle.ready().forEach((camp, i) => {
  battle.deploy(camp, places[i % places.length]);
  landed.set(camp.card, battle.time);
  if (camp.hero) battle.wait(1);
});

/** Whether a Roaster would burn the bats that come out here. */
const burns = (at: Place) =>
  battle.find("Roaster").some((one) => distance(one, at) < one.range + BURN);

battle.every(0.5, () => {
  for (const camp of battle.fighting().filter((one) => one.usable)) {
    const fights = battle.time - (landed.get(camp.card) ?? 0);
    if (camp.unit === WITCH) {
      const [witch] = battle.units(camp);
      if ((witch && !burns(witch)) || battle.timeLeft < LAST) battle.ability(camp);
    } else if (camp.hero ? camp.charges === 3 || camp.health < 30 : camp.ability === "again") {
      battle.ability(camp);
    } else if (camp.ability === "once" && (camp.health < 50 || fights > LATE)) {
      battle.ability(camp);
    }
  }
});
