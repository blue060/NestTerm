import { matches } from "./match";
self.onmessage = (e) =>
  self.postMessage(matches(e.data.lines, e.data.patterns));
