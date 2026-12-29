// What attacks brought together, and in which time.

import type { Attack, Gains, Total } from "../generated";

/** The same for any number of attacks, wherever they come from. */
export type Sums = Omit<Gains, "at" | "account" | "village">;

const HOUR = 3_600_000;
/** Longer breaks between two attacks don't count as playing, like on the server. */
const BREAK = 10 * 60_000;
/** With fewer attacks than this an average says little. */
export const ENOUGH = 20;

const nothing = (): Total => ({ gold: 0, elixir: 0, dark_elixir: 0 });

const together = (a: Total, b: Total): Total => ({
  gold: a.gold + b.gold,
  elixir: a.elixir + b.elixir,
  dark_elixir: a.dark_elixir + b.dark_elixir,
});

export function add(all: Sums[]): Sums {
  const start: Sums = {
    attacks: 0,
    gained: nothing(),
    offered: nothing(),
    taken: nothing(),
    damage: 0,
    seconds: 0,
    played: 0,
    played_loot: 0,
  };
  return all.reduce(
    (sum, one) => ({
      attacks: sum.attacks + one.attacks,
      gained: together(sum.gained, one.gained),
      offered: together(sum.offered, one.offered),
      taken: together(sum.taken, one.taken),
      damage: sum.damage + one.damage,
      seconds: sum.seconds + one.seconds,
      played: sum.played + one.played,
      played_loot: sum.played_loot + one.played_loot,
    }),
    start,
  );
}

/** Those with the same key together. */
export function grouped<K, T>(all: Iterable<T>, keyOf: (one: T) => K): Map<K, T[]> {
  const groups = new Map<K, T[]>();
  for (const one of all) {
    const key = keyOf(one);
    const group = groups.get(key);
    if (group) group.push(one);
    else groups.set(key, [one]);
  }
  return groups;
}

const total = ({ gold, elixir, dark_elixir }: NonNullable<Attack["offered"]>): Total => ({
  gold,
  elixir,
  dark_elixir: dark_elixir ?? 0,
});

/** Gold and elixir. */
export const loot = ({ gold, elixir }: { gold: number; elixir: number }) => gold + elixir;

/** Whether what was there and what was taken fit together. A misread digit can say otherwise. */
const fits = (offered: Total, gained: Total) =>
  gained.gold <= offered.gold &&
  gained.elixir <= offered.elixir &&
  gained.dark_elixir <= offered.dark_elixir;

/** Each attack on its own. What it brought belongs to the time since the one before, so all of
 * them have to be there. */
export function single(attacks: Attack[]): Map<Attack, Sums> {
  const last = new Map<string, number>();
  const sorted = attacks.toSorted((a, b) => a.at - b.at);
  return new Map(
    sorted.map((attack) => {
      const who = `${attack.account} ${attack.village}`;
      const since = attack.at - (last.get(who) ?? 0);
      last.set(who, attack.at);
      const gained = total(attack.gained);
      const offered = attack.offered && total(attack.offered);
      const known = offered !== null && fits(offered, gained);
      return [
        attack,
        {
          attacks: 1,
          gained,
          offered: known ? offered : nothing(),
          taken: known ? gained : nothing(),
          damage: attack.damage,
          seconds: attack.seconds,
          played: since < BREAK ? since : 0,
          played_loot: since < BREAK ? loot(gained) : 0,
        },
      ];
    }),
  );
}

/** Averages, or `null` where there's nothing to tell. */
export const perHour = ({ played, played_loot }: Sums) =>
  played ? Math.round((played_loot / played) * HOUR) : null;
export const perAttack = ({ attacks, gained }: Sums) =>
  attacks ? Math.round(loot(gained) / attacks) : null;
export const taken = ({ offered, taken: got }: Sums) =>
  loot(offered) ? Math.round((loot(got) / loot(offered)) * 100) : null;
export const damage = ({ attacks, damage: all }: Sums) =>
  attacks ? Math.round(all / attacks) : null;
export const took = ({ attacks, seconds }: Sums) =>
  attacks ? Math.round(seconds / attacks) : null;
export const left = ({ offered, taken: got }: Sums) => loot(offered) - loot(got);
