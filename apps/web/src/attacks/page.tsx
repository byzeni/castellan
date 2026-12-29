// The stats: what attacks brought in some time, whether that's better than before, what brings
// most, and the attacks one by one. All of it follows the time, village and account on top.

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ChartColumnIcon, ChevronRightIcon } from "lucide-react";
import { type ReactNode, useMemo, useRef, useState } from "react";
import type { Attack, Gains, Village } from "../generated";
import { attacksOptions, gainsOptions } from "../generated/@tanstack/react-query.gen";
import { AccountName, useAccountLabel } from "../ui/account";
import { buttonClass } from "../ui/button";
import { Card } from "../ui/card";
import { Choice, Segments } from "../ui/controls";
import { Empty } from "../ui/empty";
import { clock, rounded } from "../ui/format";
import { useLast } from "../ui/remember";
import { Waiting } from "../ui/waiting";
import { type Bar, Bars } from "./bars";
import { Compare } from "./compare";
import { List, type Order, when } from "./list";
import { Summary } from "./summary";
import { add, grouped, left, perHour, single, type Sums, taken } from "./sums";
import { Timeline } from "./timeline";

type Time = "last" | "today" | "week" | "month" | "all";

const TIMES: { value: Time; label: string; before: string; days: number }[] = [
  { value: "last", label: "Last 20", before: "20 before", days: 0 },
  { value: "today", label: "Today", before: "7 days before", days: 1 },
  { value: "week", label: "7 days", before: "7 before", days: 7 },
  { value: "month", label: "30 days", before: "30 before", days: 30 },
  { value: "all", label: "All", before: "", days: 0 },
];
const LAST = 20;
const VILLAGES: { value: Village; label: string }[] = [
  { value: "home", label: "Home village" },
  { value: "builder", label: "Builder Base" },
];
const ALL = "";

const HOUR = 3_600_000;
const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" });
const month = new Intl.DateTimeFormat("en-GB", { month: "short", year: "numeric" });

/** Midnight some days ago. */
function midnight(ago: number): number {
  const date = new Date();
  date.setHours(0, 0, 0, 0);
  date.setDate(date.getDate() - ago);
  return date.getTime();
}
/** Days begin when they do for the server, which can be somewhere else. */
const isIn = (at: number, from: number, to = Infinity) =>
  at >= from - 12 * HOUR && at < to - 12 * HOUR;

export function AttacksPage() {
  const { data: recent, error } = useQuery(attacksOptions());
  const { data: days } = useQuery(gainsOptions({ query: { days: true } }));
  const { data: hours = [] } = useQuery({
    ...gainsOptions({ query: { since: midnight(0) } }),
    placeholderData: keepPreviousData,
  });
  const labelOf = useAccountLabel();
  const [picked, pick] = useState<string | null>(null);
  const time = useLast("time of stats", picked, "today") as Time;
  const [village, setVillage] = useState<Village>("home");
  const [account, setAccount] = useState(ALL);
  const [order, setOrder] = useState<Order>("latest");
  const list = useRef<HTMLElement>(null);
  const each = useMemo(() => single(recent ?? []), [recent]);
  if (!recent || !days) return <Waiting error={error} />;
  if (!recent.length) {
    return (
      <Empty
        picture={<ChartColumnIcon />}
        title="No attacks yet"
        about="Loot and damage of every attack will be here"
      >
        <Link to="/" className={buttonClass("primary")}>
          Go to Live
        </Link>
      </Empty>
    );
  }

  const accounts = [...new Set(days.flatMap((one) => one.account ?? []))];
  const wanted = (one: Pick<Gains, "account" | "village">) =>
    one.village === village && (account === ALL || one.account === account);
  const { label, before: beforeTitle, days: length } = TIMES.find(({ value }) => value === time)!;
  const from = length ? midnight(length - 1) : 0;

  const own = [...each].filter(([attack]) => wanted(attack)).toReversed();
  const those = new Map(
    time === "last" ? own.slice(0, LAST) : own.filter(([attack]) => attack.at >= from),
  );
  const inTime = days.filter((one) => wanted(one) && isIn(one.at, from));
  const now = add(time === "last" ? [...those.values()] : inTime);

  const before = () => {
    if (time === "all") return null;
    if (time === "last") return add(own.slice(LAST, 2 * LAST).map(([, sums]) => sums));
    // Someone who doesn't play any more would look like others got worse.
    const still = new Set(inTime.map((one) => one.account));
    const start = midnight(time === "today" ? 7 : 2 * length - 1);
    const older = days.filter((one) => wanted(one) && isIn(one.at, start, from));
    return add(older.filter((one) => still.has(one.account)));
  };

  const builder = village === "builder";
  const byAccount = grouped(inTime, (one) => one.account);
  const under = [...those.values()].filter((sums) => (taken(sums) ?? 100) < 50);
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <div className="flex flex-wrap gap-3">
        <Segments label="Time" value={time} options={TIMES} onChange={pick} />
        {days.some((one) => one.village === "builder") && (
          <Segments
            label="Village"
            value={village}
            options={VILLAGES}
            onChange={(next) => setVillage(next as Village)}
          />
        )}
        {accounts.length > 1 && (
          <Choice
            label="Account"
            value={account}
            options={[
              { value: ALL, label: "All accounts" },
              ...accounts.map((id) => ({
                value: id,
                label: labelOf(id),
                node: <AccountName id={id} />,
              })),
            ]}
            onChange={setAccount}
          />
        )}
      </div>
      <div className="grid grid-cols-[minmax(0,1fr)] gap-3 lg:grid-cols-[21rem_minmax(0,1fr)]">
        <Summary
          title={time === "all" ? "All attacks" : label}
          now={now}
          before={before()}
          beforeTitle={beforeTitle}
          builder={builder}
        />
        <Loot
          bars={(rate) => {
            if (time === "last") return perAttackBars(those);
            if (time === "today") return hourBars(hours.filter(wanted), rate);
            const first = inTime[0]?.at ?? midnight(0);
            return length
              ? dayBars(inTime, length, rate)
              : isIn(first, midnight(45))
                ? dayBars(inTime, Math.round((midnight(0) - first) / (24 * HOUR)) + 1, rate)
                : monthBars(inTime, rate);
          }}
          rates={time !== "last" && !builder}
          builder={builder}
        >
          {!builder && (
            <button
              type="button"
              disabled={!under.length}
              onClick={() => {
                setOrder("least");
                list.current?.scrollIntoView({ behavior: "smooth", block: "start" });
              }}
              className="-mx-3.5 mt-3 -mb-3.5 flex items-center gap-3 rounded-b-xl border-t border-line px-3.5 py-2.5 text-left hover:not-disabled:bg-page"
            >
              <span className="flex-1 font-semibold">
                {under.length
                  ? `${under.length} ${under.length === 1 ? "attack" : "attacks"} took under half`
                  : "No attack took under half"}
              </span>
              <span className="text-muted">
                {under.length > 0 && `${rounded(left(add(under)))} left behind`}
              </span>
              <ChevronRightIcon
                aria-hidden="true"
                className={`size-4 text-muted ${under.length ? "" : "invisible"}`}
              />
            </button>
          )}
        </Loot>
      </div>
      <Timeline
        from={time === "last" ? (own[Math.min(LAST, own.length) - 1]?.[0].at ?? midnight(0)) : from}
        whole={time === "today"}
        account={account === ALL ? null : account}
      />
      <Compare
        attacks={those}
        accounts={[...byAccount].flatMap(([id, all]) => (id ? [{ id, sums: add(all) }] : []))}
        builder={builder}
      />
      <List
        ref={list}
        attacks={those}
        order={order}
        onOrder={setOrder}
        named={accounts.length > 1 && account === ALL}
        builder={builder}
      />
    </div>
  );
}

const PER = [
  { value: "all", label: "Total" },
  { value: "hour", label: "Per hour of playing" },
];

function Loot({
  bars,
  rates,
  builder,
  children,
}: {
  bars: (rate: boolean) => Bar[];
  /** Whether loot per hour makes sense. */
  rates: boolean;
  builder: boolean;
  children: ReactNode;
}) {
  const [per, setPer] = useState("all");
  const rate = rates && per === "hour";
  return (
    <Card>
      <div className="flex h-full flex-col">
        <div className="mb-3 flex min-h-9 flex-wrap items-center justify-between gap-3">
          <h2 className="font-semibold">Loot</h2>
          {rates && <Segments label="Loot" value={per} options={PER} onChange={setPer} />}
        </div>
        <div className="flex-1">
          <Bars bars={bars(rate)} builder={builder} rate={rate} />
        </div>
        {children}
      </div>
    </Card>
  );
}

function bar(key: string, short: string, title: string, sums: Sums, rate: boolean): Bar {
  const { gold, elixir, dark_elixir } = sums.gained;
  const all = gold + elixir;
  // Each has the same share in an hour as in all of it.
  const part = rate && all ? (perHour(sums) ?? 0) / all : 1;
  return {
    key,
    short,
    title,
    gold: Math.round(gold * part),
    elixir: Math.round(elixir * part),
    dark: Math.round(dark_elixir * part),
    left: rate ? 0 : left(sums),
  };
}

const count = ({ attacks }: Sums) => `${attacks} ${attacks === 1 ? "attack" : "attacks"}`;

const perAttackBars = (attacks: Map<Attack, Sums>): Bar[] =>
  [...attacks]
    .toReversed()
    .map(([{ at, serial, damage }, sums]) =>
      bar(`${serial}-${at}`, when(at), `${when(at)}, ${damage}%`, sums, false),
    );

function hourBars(gains: Gains[], rate: boolean): Bar[] {
  const start = midnight(0);
  return Array.from({ length: 24 }, (_, i) => {
    const at = start + i * HOUR;
    const sums = add(gains.filter((one) => one.at >= at && one.at < at + HOUR));
    return bar(
      String(i),
      clock(i * 60),
      `${clock(i * 60)} to ${clock((i + 1) * 60)}, ${count(sums)}`,
      sums,
      rate,
    );
  });
}

function dayBars(gains: Gains[], length: number, rate: boolean): Bar[] {
  return Array.from({ length }, (_, i) => {
    const [at, next] = [midnight(length - 1 - i), midnight(length - 2 - i)];
    const sums = add(gains.filter((one) => isIn(one.at, at, next)));
    return bar(String(at), day.format(at), `${day.format(at)}, ${count(sums)}`, sums, rate);
  });
}

function monthBars(gains: Gains[], rate: boolean): Bar[] {
  const months = grouped(gains, ({ at }) => month.format(at + 12 * HOUR));
  return [...months].map(([name, those]) => {
    const sums = add(those);
    return bar(name, name, `${name}, ${count(sums)}`, sums, rate);
  });
}
