// Electro Dragons
//
// 1. Finds the best place to attack from.
// 2. Two dragons clear both ends of the front first. That's the funnel: the others then fly to the
//    middle of the base instead of around it.
// 3. All others follow in a line.
// 4. Spells and hero abilities are used when they're needed.
//
// Made for about 8 Electro Dragons, 8 Balloons, a Stone Slammer, 4 Rage and 3 Freeze. Other dragons
// work, too. Set the Grand Warden to air in the game, a script can't.

// What you may want to change.

const DRAGONS = ["Electro Dragon", "Dragon", "Dragon Rider", "Super Dragon", "Inferno Dragon"];
/** What Freeze is for, the worst first. */
const FREEZE_TARGETS = [
  "Inferno Tower",
  "Scattershot",
  "Monolith",
  "Eagle Artillery",
  "Air Defense",
  "X-Bow",
];
/** Tiles from one end of the front to the other. */
const FRONT_WIDTH = 24;
/** The most seconds to wait for the funnel. */
const FUNNEL_SECONDS = 2;
/** A Rage has to reach this part of the army. */
const RAGE_SHARE = 0.5;
/** How far it reaches in tiles, and how long it works. */
const RAGE_RADIUS = 5;
const RAGE_SECONDS = 15;
/** Heroes use their ability below this health in percent. */
const HERO_HEALTH = 45;

// 1. Where to attack from.

// Looked up once, because the base doesn't change before the first unit lands.
const { buildings, defenses } = battle;
const townHall = battle.find("Town Hall")[0] ?? buildings[0];
const airDefenses = battle.find("Air Defense");

/** How strongly Air Sweepers blow at units on their way to the Town Hall, on average. */
function windOnTheWay(from: Place): number {
  const parts = [0.2, 0.4, 0.6];
  let wind = 0;
  for (const part of parts) {
    wind += battle.swept({
      x: from.x + (townHall.x - from.x) * part,
      y: from.y + (townHall.y - from.y) * part,
    });
  }
  return wind / parts.length;
}

/** How bad a place is to attack from. */
function badness(from: Place): number {
  const way = distance(from, townHall);
  // Air Defenses close to the way get destroyed early, which is good.
  const airDefensesOnTheWay = airDefenses.filter(
    (airDefense) => distance(from, airDefense) + distance(airDefense, townHall) < way + 6,
  );
  const shootRightAway = defenses.filter(
    (defense) => defense.air && distance(defense, from) <= defense.range,
  );
  return (
    way - 5 * airDefensesOnTheWay.length + 2 * shootRightAway.length + 4 * windOnTheWay(from)
  );
}

function findStart(): Place {
  let best = battle.edge[0];
  let least = Infinity;
  // Every fourth place is close enough.
  for (let i = 0; i < battle.edge.length; i += 4) {
    const bad = badness(battle.edge[i]);
    if (bad < least) {
      best = battle.edge[i];
      least = bad;
    }
  }
  return best;
}

const start = findStart();

/** Places all of a unit next to each other, over a part of the front. */
function placeInLine(unit: string, part: number) {
  const count = battle.left(unit);
  if (count > 0) battle.deploy(unit, battle.spread(start, FRONT_WIDTH * part, count));
}

/** Places one in the middle of the front. */
function placeInMiddle(unit: string) {
  if (battle.left(unit) > 0) battle.deploy(unit, start);
}

// 2. The funnel.

const funnelDragon = DRAGONS.find((dragon) => battle.left(dragon) > 3);
if (funnelDragon) {
  const ends = battle.spread(start, FRONT_WIDTH, 2);
  const countAtEnds = () =>
    battle.buildings.filter((building) => ends.some((end) => distance(end, building) < 6)).length;

  battle.deploy(funnelDragon, ends);
  const before = countAtEnds();
  battle.waitUntil(() => countAtEnds() <= before / 2, FUNNEL_SECONDS);
}

// 3. All others, as quickly as possible, so they fight together.

for (const dragon of DRAGONS) placeInLine(dragon, 0.75);
placeInMiddle("Grand Warden");
for (const { name, kind } of battle.army) if (kind === "siege") placeInMiddle(name);
placeInLine("Balloon", 0.6);

// Heroes and whoever is left go last, behind the others.
for (const { name, kind } of battle.army) if (kind === "hero") placeInMiddle(name);
for (const { name, kind } of battle.army) if (kind === "troop") placeInLine(name, 1);

// 4. Abilities and spells. They come after all units, because looking for a good moment would hold up
//    the others.

// The Grand Warden protects the others as soon as they're attacked.
battle.when(
  () => battle.units("Grand Warden").some((warden) => battle.danger(warden, "air") >= 2),
  () => battle.ability("Grand Warden"),
);

// Heroes use their ability before they fall.
for (const { name, kind } of battle.army) {
  if (kind !== "hero") continue;
  battle.when(
    () =>
      battle.heroes.some((hero) => hero.name === name && hero.ready && hero.health < HERO_HEALTH),
    () => battle.ability(name),
  );
}

// Rage goes where most of the army will be in a moment, not where only a few are left behind.
const raged: { place: Place; until: number }[] = [];
battle.every(1, () => {
  if (battle.left("Rage") === 0) return;
  const { time } = battle;
  const isRaged = (at: Place) =>
    raged.some(({ place, until }) => time < until && distance(place, at) < RAGE_RADIUS);

  const army = battle.units().map((unit) => ({
    ...battle.ahead(unit, 3),
    size: DRAGONS.includes(unit.name) ? 1 : 0.2,
  }));
  const sizeOf = (units: typeof army) => units.reduce((sum, { size }) => sum + size, 0);
  const calm = army.filter((unit) => !isRaged(unit));

  let best: Place | undefined;
  let most = sizeOf(army) * RAGE_SHARE;
  for (const unit of calm) {
    const place = battle.cover("Rage", unit, calm);
    const reached = sizeOf(calm.filter((other) => distance(place, other) < RAGE_RADIUS));
    if (reached > most && battle.danger(place, "air") >= 2) {
      best = place;
      most = reached;
    }
  }
  if (best && battle.cast("Rage", best)) {
    raged.push({ place: best, until: time + RAGE_SECONDS });
  }
});

// Freeze for a defense that has been shooting at units for a moment, together with as many others
// as possible.
let frozen: Building[] = [];
battle.every(1, () => {
  if (battle.left("Freeze") === 0) return;
  const { groups } = battle;
  const shooting = battle.find(...FREEZE_TARGETS).filter((defense) => {
    const isClose = groups.some((group) => distance(defense, group) < 9);
    const isFrozen = frozen.some((other) => distance(defense, other) < 1);
    return defense.busy >= 0.5 && isClose && !isFrozen;
  });
  // The worst one comes first in the list above.
  const rank = (defense: Building) => FREEZE_TARGETS.indexOf(defense.name);
  const [worst] = shooting.toSorted((a, b) => rank(a) - rank(b));
  if (!worst) return;

  const place = battle.cover("Freeze", worst);
  battle.cast("Freeze", place);
  frozen = battle.defenses.filter((defense) => distance(defense, place) < 3.5);
});

// Whoever didn't land tries again.
battle.wait(2);
for (const { name, kind } of battle.army) if (kind !== "spell") placeInLine(name, 0.5);
