// When each account played, and why not at other times.

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { type KeyboardEvent, useState } from "react";
import type { Period } from "../generated";
import { timesOptions } from "../generated/@tanstack/react-query.gen";
import { AccountName, useAccountLabel, useAccounts } from "../ui/account";
import { Card } from "../ui/card";
import { grouped } from "./sums";
import { lengths, type Piece, piecesOf, type State, stepped } from "./times";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const FULL = "all storages are full";

/** They differ in height, too, so nobody has to tell them apart by their color. */
const STATES: { state: State; label: string; look: string }[] = [
  { state: "played", label: "Played", look: "h-full bg-accent" },
  { state: "idle", label: "Limit reached", look: "h-1/2 bg-idle" },
  { state: "rested", label: "Resting", look: "h-1/2 bg-off" },
  { state: "other", label: "Other account", look: "h-1/4 bg-off" },
  { state: "stopped", label: "Stopped", look: "h-px bg-off" },
  {
    state: "problem",
    label: "Problem",
    look: "h-full bg-[repeating-linear-gradient(135deg,var(--color-danger)_0_3px,transparent_3px_5px)]",
  },
];

const time = new Intl.DateTimeFormat("en-GB", { timeStyle: "short" });
const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" });

/** Like `3h 5m`. */
function duration(length: number): string {
  const minutes = Math.max(1, Math.round(length / MINUTE));
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}

function told({ from, to, why }: Piece, label: string, dated: boolean): string {
  const [first, last] = [day.format(from), day.format(to - 1)];
  const start = `${dated ? `${first} ` : ""}${time.format(from)}`;
  const end = `${first === last ? "" : `${last} `}${time.format(to)}`;
  // A limit is told by its reason.
  return `${start} to ${end}, ${why ?? label.toLowerCase()}`;
}

export function Timeline({
  from,
  whole,
  account,
}: {
  from: number;
  /** Whether all of today is shown, also what's still to come. */
  whole: boolean;
  /** Only this one. */
  account: string | null;
}) {
  const { data: changes, dataUpdatedAt } = useQuery({
    ...timesOptions({ query: { since: from } }),
    placeholderData: keepPreviousData,
    refetchInterval: MINUTE,
  });
  const accounts = useAccounts();
  const labelOf = useAccountLabel();
  const [chosen, choose] = useState<{ id: string; at: number } | null>(null);
  if (!changes?.length) return null;

  const now = Math.max(dataUpdatedAt, changes.at(-1)!.at);
  // Nothing is known about the time before the first change.
  const start = Math.max(from, whole ? 0 : changes[0]!.at);
  const end = whole ? from + DAY : now;
  const devices = grouped(changes, ({ serial }) => serial);
  const rows = rowsOf(devices, accounts)
    .filter(({ id }) => account === null || id === account)
    .map(({ id, serial }) => ({
      id,
      pieces: piecesOf(devices.get(serial) ?? [], id, start, now),
    }))
    .filter(({ pieces }) => pieces.length > 0);
  if (!rows.length) return null;

  const all = rows.flatMap(({ pieces }) => pieces);
  const sums = lengths(all);
  const sum = [...sums.values()].reduce((a, b) => a + b, 0);
  const idle = all.filter(({ state }) => state === "idle");
  const onlyFull = idle.length > 0 && idle.every(({ why }) => why === FULL);
  const states = STATES.map((one) =>
    one.state === "idle" && onlyFull ? { ...one, label: "Storages full" } : one,
  );
  const lookOf = (state: State) => states.find((one) => one.state === state)!;

  const strips = rows.map(({ id, pieces }) => ({ id, pieces: stepped(pieces, start, end) }));
  const strip = strips.find(({ id }) => id === chosen?.id) ?? strips[0]!;
  const shown =
    strip.pieces.find(({ from: at, to }) => chosen && at <= chosen.at && chosen.at < to) ??
    strip.pieces.at(-1);
  const place = (at: number) => ((at - start) / (end - start)) * 100;
  const move = (event: KeyboardEvent, id: string, pieces: Piece[]) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!by) return;
    event.preventDefault();
    const at = id === strip.id && shown ? pieces.indexOf(shown) : pieces.length;
    const next = pieces[Math.min(pieces.length - 1, Math.max(0, at + by))];
    if (next) choose({ id, at: next.from });
  };
  const ends = whole
    ? ["00:00", "06:00", "12:00", "18:00", "24:00"]
    : end - start < 2 * DAY
      ? [start, end].map((at) => `${day.format(at)} ${time.format(at)}`)
      : [start, end].map((at) => day.format(at));
  return (
    <Card title="When it played">
      <div className="grid grid-cols-[minmax(0,1fr)] items-end gap-x-3.5 gap-y-1 sm:grid-cols-[11rem_minmax(0,1fr)]">
        {strips.map(({ id, pieces }, i) => (
          <div key={id} className="contents">
            <div className="flex min-w-0 justify-between gap-3 pt-2 sm:block">
              <div className="flex min-w-0 font-semibold">
                <AccountName id={id} />
              </div>
              <div className="shrink-0 text-muted">
                {playedFor(lengths(rows[i]!.pieces).get("played"))}
              </div>
            </div>
            <div
              role="listbox"
              aria-label={labelOf(id)}
              aria-orientation="horizontal"
              tabIndex={0}
              onKeyDown={(event) => move(event, id, pieces)}
              className="relative h-9 border-b border-line"
            >
              {pieces.map((piece) => {
                const { look, label } = lookOf(piece.state);
                return (
                  <div
                    key={piece.from}
                    role="option"
                    aria-selected={id === strip.id && piece === shown}
                    aria-label={told(piece, label, !whole)}
                    onPointerEnter={() => choose({ id, at: piece.from })}
                    onClick={() => choose({ id, at: piece.from })}
                    className="absolute inset-y-0 flex items-end aria-selected:bg-tint"
                    style={{
                      left: `${place(piece.from)}%`,
                      width: `${place(piece.to) - place(piece.from)}%`,
                    }}
                  >
                    <span className={`w-full ${look}`} />
                  </div>
                );
              })}
            </div>
          </div>
        ))}
        <div className="flex justify-between text-muted sm:col-start-2">
          {ends.map((text) => (
            <span key={text}>{text}</span>
          ))}
        </div>
      </div>
      {/* Always as high, whatever it says. */}
      <div className="mt-2 sm:flex sm:h-5 sm:gap-2">
        {rows.length > 1 && (
          <div className="flex h-5 min-w-0 shrink-0 font-semibold">
            <AccountName id={strip.id} />
          </div>
        )}
        <p className="line-clamp-2 h-10 min-w-0 sm:line-clamp-1 sm:h-5">
          {shown && told(shown, lookOf(shown.state).label, !whole)}
        </p>
      </div>
      <dl className="mt-3 grid grid-cols-2 gap-x-3 gap-y-2.5 border-t border-line pt-3 sm:grid-cols-3 lg:grid-cols-6">
        {states.map(({ state, label, look }) => {
          const length = sums.get(state);
          return (
            <div key={state}>
              <dt className="flex items-center gap-1.5 text-muted">
                <span aria-hidden="true" className="flex size-3 items-end">
                  <span className={`w-full ${look}`} />
                </span>
                {label}
              </dt>
              <dd>
                <span className="font-semibold">{length ? duration(length) : "–"}</span>{" "}
                {length && (
                  <span className="text-muted">
                    {Math.max(1, Math.round((length / sum) * 100))}%
                  </span>
                )}
              </dd>
            </div>
          );
        })}
      </dl>
    </Card>
  );
}

const playedFor = (length: number | undefined) =>
  length ? `${duration(length)} played` : "Didn't play";

/** Whose times are shown, and where they play: who's switched on, and who played anyway. */
function rowsOf(
  devices: Map<string, Period[]>,
  accounts: ReturnType<typeof useAccounts>,
): { id: string; serial: string }[] {
  const known = accounts.map(({ account: { id, on }, serial }) => ({ id, serial, on }));
  const others = new Map(
    [...devices].flatMap(([serial, changes]) =>
      changes.flatMap(({ account }) =>
        account && !known.some(({ id }) => id === account) ? [[account, serial] as const] : [],
      ),
    ),
  );
  const played = ({ id, serial }: { id: string; serial: string }) =>
    devices.get(serial)?.some(({ account }) => account === id);
  return [
    ...known.filter((one) => devices.has(one.serial) && (one.on || played(one))),
    ...[...others].map(([id, serial]) => ({ id, serial })),
  ];
}
