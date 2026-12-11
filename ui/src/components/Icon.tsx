// Inline SVG icons (offline: no icon fonts or CDNs). 24×24, stroke = currentColor.

const PATHS = {
  paste: "M9 4h6v3H9zM8 5H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2",
  cut: "M6 7a2 2 0 1 0 0-.01M6 17a2 2 0 1 0 0 .01M8 8l12 10M8 16 20 6",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  bold: "M7 5h6a3.5 3.5 0 0 1 0 7H7zM7 12h7a3.5 3.5 0 0 1 0 7H7z",
  italic: "M10 5h8M6 19h8M14 5l-4 14",
  underline: "M7 4v7a5 5 0 0 0 10 0V4M5 20h14",
  strike: "M5 12h14M16 7a4 3 0 0 0-8 0c0 4 8 3 8 7a4 3 0 0 1-8 0",
  sub: "M4 6l7 8M11 6l-7 8M16 20h4l-4-4a2 2 0 1 1 4-1",
  sup: "M4 10l7 8M11 10l-7 8M16 9h4l-4-4a2 2 0 1 1 4-1",
  highlight: "M4 20h8M14 4l6 6-9 9H6v-5z",
  color: "M6 18L12 4l6 14M8.5 12h7M4 21h16",
  clear: "M6 6h12M12 6v13M4 20l16-16",
  list: "M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01",
  numbered: "M10 6h10M10 12h10M10 18h10M4 5h1v4M4 9h2M4 15h2l-2 3h2",
  indent: "M10 6h10M10 12h10M10 18h10M4 9l3 3-3 3",
  outdent: "M10 6h10M10 12h10M10 18h10M7 9l-3 3 3 3",
  alignLeft: "M4 6h16M4 10h10M4 14h16M4 18h10",
  alignCenter: "M4 6h16M7 10h10M4 14h16M7 18h10",
  alignRight: "M4 6h16M10 10h10M4 14h16M10 18h10",
  alignJustify: "M4 6h16M4 10h16M4 14h16M4 18h16",
  fontGrow: "M3 19L8.5 6 14 19M5.2 14h6.6M16 10l3-3 3 3",
  fontShrink: "M3 19L8.5 6 14 19M5.2 14h6.6M16 7l3 3 3-3",
  heading: "M5 5v14M15 5v14M5 12h10M19 10v9",
  text: "M5 6V5h14v1M12 5v14M9 19h6",
  quote: "M7 7h4v4H8v3M13 7h4v4h-3v3",
  code: "M8 7l-5 5 5 5M16 7l5 5-5 5",
  todo: "M4 4h16v16H4zM8 12l3 3 5-6",
  star: "M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z",
  question: "M9.1 9a3 3 0 0 1 5.8 1c0 2-3 2.5-3 4.5M12 18h.01M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z",
  tag: "M3 12V4h8l10 10-8 8zM7.5 8h.01",
  page: "M6 3h8l4 4v14H6zM14 3v4h4M12 11v6M9 14h6",
  section: "M4 6h16M4 12h16M4 18h10M18 16v4M16 18h4",
  folder: "M3 6h6l2 2h10v11H3z",
  table: "M4 4h16v16H4zM4 10h16M4 15h16M10 4v16",
  image: "M4 5h16v14H4zM8.5 10a1.5 1.5 0 1 0 0-.01M20 15l-5-5-9 9",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
  calendar: "M4 6h16v14H4zM4 10h16M9 3v5M15 3v5",
  rule: "M4 12h16",
  system: "M3 5h18v11H3zM8 20h8M12 16v4",
  sun: "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
  moon: "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z",
  zoomIn: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM21 21l-5-5M8 11h6M11 8v6",
  zoomOut: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM21 21l-5-5M8 11h6",
  expand: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  notebook: "M6 3h12a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H6zM9 3v18M4 7h4M4 12h4M4 17h4",
  open: "M3 7h6l2 2h10v10H3zM12 12v5M9.5 14.5L12 12l2.5 2.5",
  close: "M6 6l12 12M18 6L6 18",
  plus: "M12 5v14M5 12h14",
  plusCircle: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 8v8M8 12h8",
  eyedropper: "M13 7l4 4M15.5 4.5a2.1 2.1 0 0 1 3 3L16 10l-2-2zM14 8l-8 8-1 3 3-1 8-8",
  trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
  restore: "M4 12a8 8 0 1 0 2.3-5.7M4 4v4h4",
  subpage: "M6 4v8a3 3 0 0 0 3 3h9M15 12l3 3-3 3",
  warning: "M12 3l10 18H2zM12 10v4M12 17h.01",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM21 21l-5-5",
  print: "M6 9V3h12v6M6 18H4v-7h16v7h-2M7 14h10v7H7z",
  sort: "M7 4v16M4 17l3 3 3-3M14 6h6M14 12h4M14 18h2",
  rotate: "M20 12a8 8 0 1 1-2.3-5.7M20 4v4h-4",
  alt: "M4 5h16v14H4zM8 15l2-6 2 6M8.7 13h2.6M15 9v6",
  save: "M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6",
  rowAdd: "M4 4h16v6H4zM4 14h16M12 16v6M9 19h6",
  colAdd: "M4 4h6v16H4zM14 4v16M16 12h6M19 9v6",
  rowDel: "M4 4h16v6H4zM4 14h16M9 19h6",
  colDel: "M4 4h6v16H4zM14 4v16M16 12h6",
  fill: "M5 13l7-7 7 7-7 7zM19 17c0 1.5 2 3 2 3s2-1.5 2-3a2 2 0 0 0-4 0z",
  chevron: "M9 6l6 6-6 6",
  chevronDown: "M6 9l6 6 6-6",
  help: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 17h.01M9.1 9a3 3 0 0 1 5.8 1c0 2-3 2.5-3 4.5",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.7}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
