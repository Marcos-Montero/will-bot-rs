// SPDX-License-Identifier: GPL-3.0-only
// One synthetic opening position, ten physical cards of each ordinary suit.
// The five cards visible in seat one's hand are fixed in every compatible deal.
const ranks = [1, 1, 1, 2, 2, 3, 3, 4, 4, 5]
const all = Array.from({ length: 5 }, (_, suitIndex) => ranks.map(rank => ({ suitIndex, rank }))).flat()
const visible = [all[39], all[44], all[18], all[24], all[3]]
const pool = all.filter(card => !visible.includes(card))

export const observation = {
  variant: "base", level: 1, playerCount: 2, handSize: 5, seat: 0,
  events: Array.from({ length: 10 }, (_, order) => ({
    type: "draw", playerIndex: order < 5 ? 0 : 1, order,
    ...(order < 5 ? { suitIndex: -1, rank: -1 } : visible[order - 5]),
  })),
}
export const firstSeed = 122506
export function compatibleDeal(index) {
  const unknown = pool.slice()
  let seed = firstSeed + index
  for (let i = unknown.length - 1; i > 0; i--) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    const j = Math.floor(seed / 2 ** 32 * (i + 1))
    ;[unknown[i], unknown[j]] = [unknown[j], unknown[i]]
  }
  return [...unknown.slice(0, 5), ...visible, ...unknown.slice(5)]
}
