// SPDX-License-Identifier: GPL-3.0-only
// Names and suit orders follow Hanab Live. The six-suit Rainbow key is historical.
const ordinary = ["Red", "Yellow", "Green", "Blue", "Purple"]
const letters = { Black: "k", White: "w", Rainbow: "m", Pink: "i", Prism: "i", Brown: "n", Teal: "t", Omni: "o",
  "Muddy Rainbow": "m", "Cocoa Rainbow": "c", "Dark Rainbow": "d" }
export const variants = {
  base: { id: 0, name: "No Variant", suits: ordinary, shortForms: ["r", "y", "g", "b", "p"] },
  base6: { id: 1, name: "6 Suits", suits: [...ordinary, "Teal"], shortForms: ["r", "y", "g", "b", "p", "t"] },
}
for (const [suit, five, six] of [
  ["Black", 21, 2], ["White", 22, 13], ["Rainbow", 16, 3],
  ["Prism", 1465, 1464], ["Pink", 107, 106], ["Brown", 70, 69],
  ["Omni", 177, 176], ["Muddy Rainbow", 161, 160], ["Cocoa Rainbow", 291, 290], ["Dark Rainbow", 23, 11],
]) {
  for (const [size, id] of [[5, five], [6, six]]) {
    const suits = [...ordinary.slice(0, size - 1), suit]
    const key = suit === "Rainbow" && size === 6 ? "rainbow" : suit[0].toLowerCase() + suit.slice(1).replaceAll(" ", "") + size
    variants[key] = { id, name: suit + " (" + size + " Suits)", suits,
      shortForms: suits.map(name => letters[name] ?? name[0].toLowerCase()) }
  }
}

for (const [prefix, label, flag, five, six] of [
  ["pinkOnes", "Pink-Ones", "specialRankAllClueRanks", 327, 326],
  ["deceptiveOnes", "Deceptive-Ones", "specialRankDeceptive", 1672, 1671],
]) {
  for (const [size, id] of [[5, five], [6, six]]) {
    variants[prefix + size] = {
      ...variants[size === 5 ? "base" : "base6"], id, name: label + " (" + size + " Suits)",
      specialRank: 1, [flag]: true, clueRanks: [2,3,4,5],
    }
  }
}

export function resolveVariant(profile) {
  if (typeof profile === "object" && Array.isArray(profile?.suits)) return profile
  if (Object.hasOwn(variants, profile)) return variants[profile]
  throw Error("Unknown reference variant: " + JSON.stringify(profile))
}
