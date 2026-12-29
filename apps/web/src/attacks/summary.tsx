// What attacks brought in the chosen time, and how that compares with the time before.

import { TrendingDownIcon, TrendingUpIcon } from "lucide-react";
import { Amount } from "../ui/amount";
import { Card } from "../ui/card";
import { rounded } from "../ui/format";
import { type Sums, damage, ENOUGH, perAttack, perHour, taken, took } from "./sums";

/** Smaller changes are chance. */
const CHANGED = 0.1;

type Fact = {
  name: string;
  of: (sums: Sums) => number | null;
  show: (value: number) => string;
  /** Whether more is better. Otherwise it's just told. */
  better?: true;
};

const percent = (value: number) => `${value}%`;
const time = (seconds: number) =>
  seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m ${seconds % 60}s`;

const HOME: Fact[] = [
  { name: "Per hour of playing", of: perHour, show: rounded, better: true },
  { name: "Per attack", of: perAttack, show: rounded, better: true },
  { name: "Loot taken", of: taken, show: percent, better: true },
  { name: "Damage", of: damage, show: percent, better: true },
  { name: "Duration", of: took, show: time },
  { name: "Attacks", of: ({ attacks }) => attacks, show: String },
];
const BUILDER = HOME.filter(({ name }) => name !== "Loot taken");

export function Summary({
  title,
  now,
  before,
  beforeTitle,
  builder,
}: {
  title: string;
  now: Sums;
  /** `null` if there can't be anything to compare with. */
  before: Sums | null;
  beforeTitle: string;
  builder: boolean;
}) {
  const { gold, elixir, dark_elixir } = now.gained;
  return (
    <Card title={title}>
      <div className="grid gap-1 text-lg font-semibold">
        <Amount of={builder ? "builder_gold" : "gold"} value={gold} />
        {!builder && <Amount of="elixir" value={elixir} />}
        {!builder && <Amount of="dark_elixir" value={dark_elixir} />}
      </div>
      <table className="mt-3 w-full">
        <thead className="text-muted">
          <tr className="border-b border-line">
            <th className="py-1.5 text-left font-normal">{builder ? "Gold" : "Gold and elixir"}</th>
            <th className="font-normal">
              <span className="sr-only">{title}</span>
            </th>
            <th className="w-24 text-right font-normal">{beforeTitle}</th>
          </tr>
        </thead>
        <tbody>
          {(builder ? BUILDER : HOME).map((fact) => (
            <Row key={fact.name} fact={fact} now={now} before={before} />
          ))}
        </tbody>
      </table>
    </Card>
  );
}

function Row({
  fact: { name, of, show, better },
  now,
  before,
}: {
  fact: Fact;
  now: Sums;
  before: Sums | null;
}) {
  const [value, old] = [of(now), before && of(before)];
  const enough = now.attacks >= ENOUGH && (before?.attacks ?? 0) >= ENOUGH;
  const change = value !== null && old ? value / old - 1 : 0;
  const shown = better && enough && Math.abs(change) >= CHANGED;
  return (
    <tr>
      <th className="py-1 text-left font-normal text-muted">{name}</th>
      <td className="text-right">
        <span className="inline-flex items-center gap-1.5 font-semibold">
          {value === null ? "–" : show(value)}
          {/* Always as wide, so the numbers stay in line. */}
          <span className="w-4">{shown && <Trend up={change > 0} />}</span>
        </span>
      </td>
      <td className="text-right text-muted">{old === null ? "–" : show(old)}</td>
    </tr>
  );
}

const Trend = ({ up }: { up: boolean }) =>
  up ? (
    <TrendingUpIcon aria-label="better" className="size-4 text-accent-deep" />
  ) : (
    <TrendingDownIcon aria-label="worse" className="size-4 text-danger" />
  );
