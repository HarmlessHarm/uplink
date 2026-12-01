// All copy and link targets for the landing page. Keep it plain and
// non-technical: this page is for addon developers deciding whether
// Uplink is worth a look, not the docs.

// The Discord invite is a placeholder until the server exists.
export const links = {
  discord: '#feedback',
  github: 'https://github.com/HarmlessHarm/uplink',
};

export const nav = [
  { href: '#how', label: 'How it works' },
  { href: '#ideas', label: 'What you could build' },
  { href: '#why', label: 'Why Uplink' },
];

export const flow = [
  { icon: 'game', title: 'Your addon', text: 'Saves its data, as it does today' },
  { icon: 'file', title: 'Saved files', text: "On the player's PC, written when they log out" },
  { icon: 'dish', title: 'Uplink', text: 'Picks up the files and carries the data', hub: true },
  { icon: 'web', title: 'Your website', text: "Or our shared backend, if you don't run one" },
];

export const ideas = [
  {
    icon: 'players',
    dir: [{ text: 'Player to player', tone: 'out' }],
    title: 'Share data between players',
    text: 'Combine auction prices from everyone who uses your addon, or show a guild which members can craft what.',
  },
  {
    icon: 'chart',
    dir: [{ text: 'Game to web', tone: 'out' }],
    title: 'Show game data on a website',
    text: 'Let players check their stats, gold or loot history from their phone.',
  },
  {
    icon: 'roster',
    dir: [{ text: 'Web to game', tone: 'in' }],
    title: 'Send plans from a website into the game',
    text: 'A raid leader sets the roster on a website, and every raider sees it in game at their next login.',
  },
  {
    icon: 'both',
    dir: [
      { text: 'Both', tone: 'out' },
      { text: 'ways', tone: 'in' },
    ],
    title: 'Keep going outside the game',
    text: 'Players queue crafts on a website during the day and find them ready in game in the evening.',
  },
];

export const reasons = [
  {
    title: 'No app of your own',
    text: "Players don't want a separate tool for every addon, and you don't want to build one. Uplink is shared by every addon that uses it.",
  },
  {
    title: 'Little to add',
    text: 'Tell Uplink which data to send and where. Your addon keeps saving data the way it already does.',
  },
  {
    title: 'Server optional',
    text: 'Have a server? Uplink sends data straight to it. If not, our shared backend can store and sync it for you.',
  },
  {
    title: "Safe for players' accounts",
    text: 'Uplink never clicks, buys or acts in game. It only works with the files WoW already saves.',
  },
  {
    title: 'Players stay in control',
    text: 'Players approve each addon before any of its data leaves their PC.',
  },
  {
    title: 'Free and open source',
    text: 'The code is public, and you can run every part of it yourself.',
  },
];

export const roadmap = [
  { state: 'done', label: 'Done', title: 'Design', text: 'The plan for the app, the addon side and the shared backend.' },
  { state: 'now', label: 'Now', title: 'Prototype', text: 'A working app with a first addon plugged in.' },
  { state: 'next', label: 'Next', title: 'Shared backend', text: 'Store and sync data without running your own server.' },
  {
    state: 'later',
    label: 'Later',
    title: 'Plugin directory',
    text: 'Where players find addons that work with Uplink and add them in one click.',
  },
];
