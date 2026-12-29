import { deviceStatus } from "../device";
import type { Account, Day, Device, Loot } from "../generated";

/** What the bot does with an account, or why nothing. `null` if there's only the device's state
 * to tell. */
export function accountStatus({ id, on }: Account, device: Device): string | null {
  const { account, state, waits } = device.bot;
  if (!on) return "Off";
  if (state === "stopped") return null;
  const why = waits[id];
  if (account === id) return why ? `${deviceStatus(device)}, ${why}` : deviceStatus(device);
  if (why) return why[0]!.toUpperCase() + why.slice(1);
  return state === "playing" ? "Waiting for its turn" : null;
}

/** What an account did at home today, on all devices. */
const daysToday = (days: Day[], id: string) => {
  const today = new Date().toLocaleDateString("sv-SE");
  return days.filter(({ account, date, attacks }) => account === id && date === today && attacks);
};

/** How often it attacked today, in words. */
export function attacksToday(days: Day[], id: string): string {
  const count = daysToday(days, id).reduce((all, { attacks }) => all + attacks, 0);
  return `${count || "No"} ${count === 1 ? "attack" : "attacks"} today`;
}

/** What an account won today. */
export function lootToday(days: Day[], id: string): Loot {
  const those = daysToday(days, id);
  const total = (of: keyof Loot) => those.reduce((all, { gained }) => all + (gained[of] ?? 0), 0);
  return {
    gold: total("gold"),
    elixir: total("elixir"),
    dark_elixir: total("dark_elixir") || null,
  };
}
