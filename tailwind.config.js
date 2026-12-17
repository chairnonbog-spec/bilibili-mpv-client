/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{vue,js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        // B 站品牌色系
        bili: {
          pink: "#FB7299",
          "pink-hover": "#FC8BAB",
          "pink-light": "#FFF0F5",
          blue: "#00AEEC",
          "blue-hover": "#33BEF0",
          text: "#18191C",
          subtext: "#61666D",
          faint: "#9499A0",
          line: "#E3E5E7",
          bg: "#F4F4F4",
          card: "#FFFFFF",
        },
      },
      borderRadius: {
        bili: "8px",
      },
      boxShadow: {
        card: "0 2px 8px rgba(0,0,0,0.08)",
        "card-hover": "0 6px 20px rgba(0,0,0,0.12)",
      },
    },
  },
  plugins: [],
};
