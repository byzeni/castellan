// Single attacks, the latest or the most telling first.

import { type Ref, useState } from "react";
import type { Attack } from "../generated";
import { useSettings } from "../settings";
import { AccountName } from "../ui/account";
import { Amount } from "../ui/amount";
import { Button } from "../ui/button";
import { Segments } from "../ui/controls";
import { loot, type Sums, taken } from "./sums";
import { isToday } from "./today";

const ROWS = 10;
const MORE = 50;

const time = new Intl.DateTimeFormat("en-GB", { timeStyle: "short" });
const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" });
export const when = (at: number) =>
  isToday(at) ? time.format(at) : `${day.format(at)} ${time.format(at)}`;

export type Order = "latest" | "most" | "least";

const ORDERS: { value: Order; label: string }[] = [
  { value: "latest", label: "Latest" },
  { value: "most", label: "Most loot" },
  { value: "least", label: "Least taken" },
];

type One = [Attack, Sums];

const FIRST: Record<Order, (a: One, b: One) => number> = {
  latest: ([a], [b]) => b.at - a.at,
  most: ([a], [b]) => loot(b.gained) - loot(a.gained),
  // Where nothing is known about it comes last.
  least: ([, a], [, b]) => (taken(a) ?? 101) - (taken(b) ?? 101),
};

export function List({
  attacks,
  order,
  onOrder,
  named,
  builder,
  ref,
}: {
  attacks: Map<Attack, Sums>;
  order: Order;
  onOrder: (order: Order) => void;
  /** Whether to say whose they are. */
  named: boolean;
  builder: boolean;
  ref: Ref<HTMLElement>;
}) {
  const [rows, setRows] = useState(ROWS);
  const orders = builder ? ORDERS.filter(({ value }) => value !== "least") : ORDERS;
  const sorted = [...attacks].toSorted(FIRST[builder && order === "least" ? "latest" : order]);
  return (
    <section
      ref={ref}
      className="scroll-mt-3 overflow-hidden rounded-xl border border-line bg-card"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 p-3.5">
        <h2 className="font-semibold">Attacks</h2>
        <Segments
          label="First"
          value={orders.some(({ value }) => value === order) ? order : "latest"}
          options={orders}
          onChange={(next) => onOrder(next as Order)}
        />
      </div>
      <ol>
        {sorted.slice(0, rows).map(([attack, sums]) => (
          <Row
            key={`${attack.serial}-${attack.at}`}
            attack={attack}
            share={taken(sums)}
            named={named}
          />
        ))}
      </ol>
      {!sorted.length && (
        <p className="border-t border-line px-3.5 py-2.5 text-muted">No attacks in this time</p>
      )}
      {sorted.length > rows && (
        <div className="border-t border-line p-3.5">
          <Button onClick={() => setRows(rows + MORE)}>Show more</Button>
        </div>
      )}
    </section>
  );
}

function Row({
  attack: { at, village, account, gained, damage, seconds, how },
  share,
  named,
}: {
  attack: Attack;
  /** Of what there was to take, in percent. */
  share: number | null;
  named: boolean;
}) {
  const { settings } = useSettings();
  const script = settings?.scripts.find(({ id }) => id === how.script)?.name;
  const about = [
    how.rule,
    script,
    how.town_hall && `Town Hall ${how.town_hall}`,
    how.skipped && `${how.skipped} skipped`,
  ].filter(Boolean);
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line px-3.5 py-2.5 sm:gap-x-5">
      <time className="text-muted sm:w-24">{when(at)}</time>
      <span className="flex flex-1 flex-wrap gap-y-1 max-sm:order-1 max-sm:basis-full *:w-1/3 sm:*:w-28">
        <Amount of={village === "builder" ? "builder_gold" : "gold"} value={gained.gold} />
        {village === "home" && <Amount of="elixir" value={gained.elixir} />}
        {village === "home" && gained.dark_elixir !== null && (
          <Amount of="dark_elixir" value={gained.dark_elixir} />
        )}
      </span>
      {named && account && (
        <span className="flex min-w-0 max-sm:flex-1">
          <AccountName id={account} />
        </span>
      )}
      <span className="ml-auto flex text-right *:sm:w-20">
        {village === "home" && (
          <span className="text-muted max-sm:hidden">
            {share === null ? "–" : `${share}% taken`}
          </span>
        )}
        <span className="font-semibold">{damage}%</span>
        <span className="text-muted max-sm:ml-2">{seconds} s</span>
      </span>
      {about.length > 0 && (
        <span className="order-2 basis-full truncate text-muted sm:pl-29">{about.join(", ")}</span>
      )}
    </li>
  );
}
