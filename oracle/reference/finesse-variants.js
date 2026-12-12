// SPDX-License-Identifier: GPL-3.0-only
// Names and suit orders follow Hanab Live. The six-suit Rainbow key is historical.
import catalog from "../../catalog/variants.json" with { type: "json" }
const byKey = new Map()
for (const [name, id, index] of catalog.names) {
  const descriptor = { name, id, ...catalog.profiles[index] }
  byKey.set(name, descriptor)
  byKey.set(id, descriptor)
}
const ordinary = ["Red", "Yellow", "Green", "Blue", "Purple"]
// Exceptions to the suit's first letter in the same pinned suits.json used
// by getShortForms, plus Will's three explicit overrides.
const abbreviations = {
  Black:"k", Pink:"i", Brown:"n", Rainbow:"m", Null:"u", "Light Pink":"i", Prism:"i",
  "Dark Rainbow":"m", "Dark Pink":"i", Gray:"a", "Dark Brown":"n", "Dark Omni":"o",
  "Dark Null":"u", "Cocoa Rainbow":"m", "Gray Pink":"i", "Dark Prism":"i", "Dark Orange":"o",
}
function shortForms(suits) {
  const used = []
  for (const suit of suits) {
    const letter = abbreviations[suit] ?? suit[0].toLowerCase()
    const fixed = suit === "Black" || suit === "Pink" || suit === "Brown"
    used.push(!fixed && used.includes(letter)
      ? [...suit.toLowerCase()].find(char => !used.includes(char))
      : letter)
  }
  return used
}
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
      shortForms: shortForms(suits) }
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
  if (typeof profile === "object" && Array.isArray(profile?.suits))
    return profile.shortForms ? profile : { ...profile, shortForms: shortForms(profile.suits) }
  if (Object.hasOwn(variants, profile)) return variants[profile]
  const descriptor = byKey.get(profile)
  if (descriptor) return { ...descriptor, shortForms: shortForms(descriptor.suits) }
  throw Error("Unknown reference variant: " + JSON.stringify(profile))
}

// State.allValidClues omits a special rank under these flags. direct_clues uses
// the optional clueRanks list instead, which can differ in custom profiles.
export function legalRankClue(rules, value) {
  return Number.isInteger(value) && value >= 1 && value <= 5 && !(value === rules.specialRank &&
    (rules.specialRankNoClueRanks || rules.specialRankAllClueRanks || rules.specialRankDeceptive))
}
