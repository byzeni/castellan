// When an account played, and what went on at other times.

import type { Period } from "../generated";

export type State = "played" | "idle" | "rested" | "other" | "stopped" | "problem";

/** What went on from some time to another. */
export type Piece = { from: number; to: number; state: State; why: string | null };

const MINUTE = 60_000;
/** How exact a strip can be, in milliseconds. All of them fit into a day. */
const STEPS = [5, 10, 30, 60, 120, 360, 720, 1440].map((minutes) => minutes * MINUTE);
/** More steps than this can't be told apart. */
const MOST = 360;

/** What a device's changes, the oldest first, say about one of its accounts. */
export function piecesOf(changes: Period[], account: string, from: number, now: number): Piece[] {
  const all: Piece[] = [];
  changes.forEach((change, i) => {
    const [start, end] = [Math.max(from, change.at), changes[i + 1]?.at ?? now];
    if (end <= start) return;
    const state = stateOf(change, account);
    const why = state === "other" ? null : change.why;
    const last = all.at(-1);
    if (last && last.state === state && last.why === why) last.to = end;
    else all.push({ from: start, to: end, state, why });
  });
  return all;
}

function stateOf({ what, account: who }: Period, account: string): State {
  if (what === "paused") return "stopped";
  if ((what === "played" || what === "idle") && who !== account) return "other";
  return what;
}

/** How long each state went on. */
export function lengths(pieces: Piece[]): Map<State, number> {
  const all = new Map<State, number>();
  for (const { from, to, state } of pieces) all.set(state, (all.get(state) ?? 0) + to - from);
  return all;
}

/** The same in steps that can be seen, each with what went on for most of it. */
export function stepped(pieces: Piece[], from: number, to: number): Piece[] {
  const step = STEPS.find((one) => (to - from) / one <= MOST) ?? STEPS.at(-1)!;
  const out: Piece[] = [];
  let first = 0;
  for (let at = from; at < to; at += step) {
    const end = Math.min(at + step, to);
    while (pieces[first] && pieces[first]!.to <= at) first++;
    const most = longest(pieces, first, at, end);
    if (!most) continue;
    const last = out.at(-1);
    // Where nothing is known there's a gap.
    if (last && last.to === at && last.state === most.state && last.why === most.why) last.to = end;
    else out.push({ ...most, from: at, to: end });
  }
  const [start, now] = [pieces[0], pieces.at(-1)];
  if (start && now && out.length) {
    out[0]!.from = Math.max(out[0]!.from, start.from);
    out.at(-1)!.to = Math.min(out.at(-1)!.to, now.to);
  }
  return out;
}

/** What went on for most of a step, all its times together. */
function longest(pieces: Piece[], first: number, at: number, end: number): Piece | null {
  const times = new Map<string, { piece: Piece; time: number }>();
  for (let i = first; pieces[i] && pieces[i]!.from < end; i++) {
    const piece = pieces[i]!;
    const key = `${piece.state} ${piece.why}`;
    const known = times.get(key) ?? { piece, time: 0 };
    known.time += Math.min(piece.to, end) - Math.max(piece.from, at);
    times.set(key, known);
  }
  const all = [...times.values()];
  return all.length ? all.reduce((a, b) => (b.time > a.time ? b : a)).piece : null;
}
