// School diagrams from the app's own drawings, with their labels spelled by the app
// (src-tauri/src/templates.rs, school_catalog.rs). Image engines get these labels
// wrong and small engines cannot draw at all. Each drawing keeps to the left of
// x = 480: the labels take the right of the card.
import { DRAWINGS as core } from "./school/core";
import { DRAWINGS as body } from "./school/body";
import { DRAWINGS as life } from "./school/life";
import { DRAWINGS as earth } from "./school/earth";
import { DRAWINGS as science } from "./school/science";
import { DRAWINGS as extra } from "./school/extra";
import { DRAWINGS as physics } from "./school/physics";
import { DRAWINGS as cycles } from "./school/cycles";
import { DRAWINGS as chemistry } from "./school/chemistry";
import { DRAWINGS as fields } from "./school/fields";
import { DRAWINGS as more } from "./school/more";
import { DRAWINGS as more2 } from "./school/more2";
import { DRAWINGS as more3 } from "./school/more3";

export type SchoolDrawing = { draw: () => JSX.Element; anchors: Record<string, [number, number]>; /** Parts the drawing numbers itself, in order: listed as a key. */ key?: string[] };

export const SCHOOL_DRAWINGS: Record<string, SchoolDrawing> = { ...core, ...body, ...life, ...earth, ...science, ...extra, ...physics, ...cycles, ...chemistry, ...fields, ...more, ...more2, ...more3 };

// Which label goes on which line so the leader lines do not cross. Sorting by height
// alone crossed them on the heart: parts at one height but far apart in x. Swapping
// the two ends of any crossing pair always shortens the lines, so it must finish.
export function uncrossed<T>(items: T[], anchor: (item: T) => [number, number], endX: number, endY: (slot: number) => number): T[] {
  const order = [...items].sort((a, b) => anchor(a)[1] - anchor(b)[1]);
  const crosses = (a: [number, number], b: [number, number], c: [number, number], d: [number, number]) => {
    const side = (p: [number, number], q: [number, number], r: [number, number]) => (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    return side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0;
  };
  for (let round = 0; round < order.length * order.length; round++) {
    let swapped = false;
    for (let i = 0; i < order.length; i++) {
      for (let j = i + 1; j < order.length; j++) {
        if (crosses(anchor(order[i]), [endX, endY(i)], anchor(order[j]), [endX, endY(j)])) {
          [order[i], order[j]] = [order[j], order[i]];
          swapped = true;
        }
      }
    }
    if (!swapped) break;
  }
  return order;
}
