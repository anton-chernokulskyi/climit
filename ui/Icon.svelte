<script>
  export let name;
  export let size = 16;
  const paths = {
    folder: "M3 7V5a1 1 0 0 1 1-1h5l3 3h8a1 1 0 0 1 1 1v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Zm0 3h18",
    history: "M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l3 2",
    handoff: "M4 5h10M4 10h7M4 15h5M12 16h9m-4-4 4 4-4 4",
    refresh: "M20 5v6h-6M4 19v-6h6M20 11a8 8 0 0 0-14-4M4 13a8 8 0 0 0 14 4",
    settings:
      "M3 7h6m4 0h8M3 17h11m4 0h3M13 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M18 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
    theme: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 3v18M15 5v14M18 7v10",
    bar: "M3 5h18v14H3zM3 10h18M15 7.5h.2M18 7.5h.2",
    login: "M12 2v10M6 5a9 9 0 1 0 12 0",
    bell: "M4 17h16l-2-4V9a6 6 0 0 0-12 0v4zM10 20q2 2 4 0M12 3V2",
    guard: "M12 2 4 5v6q0 7 8 11 8-4 8-11V5zM8.5 11.5l2.5 2.5 5-5",
    stop: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M8 12h8",
    day: "M3 6h18v15H3zM7 3v5M17 3v5M3 11h18",
    slack: "M5 7h14M12 3v8M5 17h14",
    term: "M2 4h20v16H2zM6 9l3 3-3 3M12 15h5",
    back: "M15 5l-7 7 7 7",
    right: "M9 5l7 7-7 7",
    pause: "M9 6v12m6-12v12",
  };
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={name === "pause" ? 2.8 : 1.75}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>
