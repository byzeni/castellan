// What brings most: accounts, rules, scripts, or how much there was to take, one under the other.

import { type ReactNode, useState } from "react";
import type { Attack } from "../generated";
import { useSettings } from "../settings";
import { AccountName } from "../ui/account";
import { Card } from "../ui/card";
import { Segments } from "../ui/controls";
import { rounded } from "../ui/format";
import { add, damage, ENOUGH, grouped, loot, perAttack, perHour, type Sums, taken } from "./sums";

export type Group = { key: string; name: ReactNode; sums: Sums };

/** Gold and elixir a base offered, up to these. */
const OFFERS: [number, string][] = [
  [300_000, "Up to 300k"],
  [600_000, "300k to 600k"],
  [1_000_000, "600k to 1m"],
  [2_000_000, "1m to 2m"],
  [3_000_000, "2m to 3m"],
  [5_000_000, "3m to 5m"],
  [Infinity, "Over 5m"],
];

/** Those with the same key together. Without one it isn't known. */
function groups(
  attacks: Map<Attack, Sums>,
  keyOf: (attack: Attack) => string | null,
  nameOf: (key: string) => ReactNode,
): Group[] {
  const all = grouped(attacks, ([attack]) => keyOf(attack));
  return [...all].flatMap(([key, those]) =>
    key === null ? [] : [{ key, name: nameOf(key), sums: add(those.map(([, sums]) => sums)) }],
  );
}

const place = ({ name }: Group) => OFFERS.findIndex(([, offer]) => offer === name);
const few = ({ sums }: Group) => sums.attacks < ENOUGH;

export function Compare({
  attacks,
  accounts,
  builder,
}: {
  attacks: Map<Attack, Sums>;
  /** Those come from the whole time, the others only from the attacks at hand. */
  accounts: { id: string; sums: Sums }[];
  builder: boolean;
}) {
  const [chosen, choose] = useState<string | null>(null);
  const { settings } = useSettings();
  const scriptName = (id: string) =>
    settings?.scripts.find((script) => script.id === id)?.name ?? "Removed script";
  const by = {
    account: accounts.map(({ id, sums }) => ({ key: id, name: <AccountName id={id} />, sums })),
    rule: groups(
      attacks,
      ({ how }) => how.rule,
      (rule) => rule,
    ),
    script: groups(
      attacks,
      // Who has no rule is from before that was written down.
      ({ how, village }) => how.script ?? (how.rule || village === "builder" ? "" : null),
      (id) => (id ? scriptName(id) : "Without a script"),
    ),
    offer: groups(
      attacks,
      ({ offered }) => (offered ? OFFERS.find(([most]) => loot(offered) < most)![1] : null),
      (name) => name,
    ),
  };
  // What can't tell two apart yet isn't offered, but the loot there always is.
  const views = [
    { value: "account", label: "Accounts" },
    { value: "rule", label: "Rules" },
    { value: "script", label: "Scripts" },
    { value: "offer", label: "Loot there" },
  ].filter(({ value }) => (value === "offer" ? !builder : by[value as keyof typeof by].length > 1));
  // Rules can be changed right away, so they come first.
  const usual = views.find(({ value }) => value === "rule") ?? views[0];
  const view = views.find(({ value }) => value === chosen) ?? usual;
  if (!view) return null;
  // Those with too few attacks say little, so they're last.
  const worth = ({ sums }: Group) => (builder ? damage(sums) : perHour(sums)) ?? 0;
  const all = by[view.value as keyof typeof by];
  const shown =
    view.value === "offer"
      ? all.toSorted((a, b) => place(a) - place(b))
      : all.toSorted((a, b) => Number(few(a)) - Number(few(b)) || worth(b) - worth(a));
  const most = Math.max(1, ...shown.filter((one) => !few(one)).map(worth));
  return (
    <Card>
      <div className="mb-2 flex flex-wrap items-center justify-between gap-3">
        <h2 className="font-semibold">What brings most</h2>
        {views.length > 1 && (
          <Segments label="Compare" value={view.value} options={views} onChange={choose} />
        )}
      </div>
      <div className="-mx-3.5 overflow-x-auto">
        <table className="w-full">
          <thead className="text-muted">
            <tr className="*:px-3.5 *:py-1.5 *:text-right *:font-normal *:first:text-left">
              <th>{view.label}</th>
              <th>Attacks</th>
              <th>Per attack</th>
              {!builder && <th className="max-sm:hidden">Taken</th>}
              <th className={builder ? "" : "max-sm:hidden"}>Damage</th>
              {!builder && <th className="sm:w-2/5">Per hour</th>}
            </tr>
          </thead>
          <tbody>
            {shown.map((one) => (
              <tr
                key={one.key}
                className={`border-t border-line *:px-3.5 *:py-2.5 *:text-right *:first:text-left ${few(one) ? "text-muted" : ""}`}
              >
                <th className="font-semibold">
                  <span className="flex min-w-0">{one.name}</span>
                </th>
                <td>{one.sums.attacks}</td>
                <td>{shorten(perAttack(one.sums))}</td>
                {!builder && <td className="max-sm:hidden">{percent(taken(one.sums))}</td>}
                <td className={builder ? "" : "max-sm:hidden"}>{percent(damage(one.sums))}</td>
                {!builder && (
                  <td>
                    <span className="flex items-center justify-end gap-3">
                      {!few(one) && (
                        <span className="flex h-2 max-w-48 flex-1 justify-end max-sm:hidden">
                          <span
                            className="rounded-full bg-accent"
                            style={{ width: `${(worth(one) / most) * 100}%` }}
                          />
                        </span>
                      )}
                      <span className="w-12">{shorten(perHour(one.sums))}</span>
                    </span>
                  </td>
                )}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </Card>
  );
}

const shorten = (value: number | null) => (value === null ? "–" : rounded(value));
const percent = (value: number | null) => (value === null ? "–" : `${value}%`);
