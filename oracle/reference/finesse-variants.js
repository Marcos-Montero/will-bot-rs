// Will-Bot browser adaptation, finesse.cards. GPL-3.0.
// Purple is an ordinary suit and corresponds to white in Finesse.
const baseSuits = ["Red", "Yellow", "Green", "Blue", "Purple"]
export const variants = {
  base: { id: 0, name: "No Variant", suits: baseSuits, shortForms: ["r", "y", "g", "b", "p"] },
  rainbow: { id: 66, name: "Rainbow (6 Suits)", suits: [...baseSuits, "Rainbow"], shortForms: ["r", "y", "g", "b", "p", "m"] },
}
