# apps/web

The website at `uplink.harmless.tools`. For now it is one page: the landing page for addon developers. Docs for addon authors, account settings and the plugin directory come later.

React 18 + Vite 5, plain JSX and CSS, no router yet.

```
npm install          # from the repo root (npm workspaces)
npm run dev:web      # http://localhost:5174
npm run build:web    # static files in apps/web/dist
npm run preview:web  # serve the build on :5174
```

- `src/content.js`: all copy and link targets in one place. The Discord button is a placeholder (`#feedback`) until the server exists.
- `src/components/`: one file per section. `Dish.jsx` is the v10 brand icon (`assets/icons/uplink-icon-dish-curved-brass-v10.svg`) as a reusable symbol.
- `public/favicon.svg`: a copy of that icon without its metadata. `public/CNAME` holds the custom domain.

## Deploy

`.github/workflows/pages.yml` builds this app and publishes it to GitHub Pages on every push to `main` that touches it (or by hand from the Actions tab). One-time setup: Settings > Pages > Source: GitHub Actions, custom domain `uplink.harmless.tools`, and a DNS `CNAME` record `uplink` pointing to `harmlessharm.github.io`.
- The page is dark only, on purpose: the navy and brass workshop look is the brand.

Design history: the landing page went through four drafts (v1 to v4) before it was built here.
