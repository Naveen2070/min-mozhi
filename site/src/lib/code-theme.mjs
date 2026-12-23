// The dark code-block theme, in the site's own navy, blue and yellow.
const color = (scope, foreground) => ({ scope, settings: { foreground } });

export const darkCodeTheme = {
  name: "mimz-dark",
  type: /** @type {const} */ ("dark"),
  colors: {
    "editor.background": "#0d1a2e",
    "editor.foreground": "#e8eef7",
  },
  settings: [
    color(["comment"], "#8ba0c4"),
    color(["keyword", "storage"], "#ffd60a"),
    color(["support.type", "constant", "variable.language"], "#6cb6ff"),
    color(["string"], "#a5d8ff"),
    color(["entity.name", "support.function"], "#7ee2b8"),
  ],
};
