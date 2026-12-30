// The other half of a game against bots: the engine, in a worker of its own,
// so that a bot can think while the table moves. The page starts it
// (`crabomination_client/src/local_match/browser.rs`) and says what is played;
// this fetches the nets the bots play with and starts the same program again,
// which sees that it has no window and plays the match.
import init from "./crabomination_client.js";

// What is said before the program listens for itself.
const early = [];
self.onmessage = ({ data }) => {
    if (typeof data === "string") {
        early.push(data);
        return;
    }
    begin(data);
};

async function begin({ program, nets, game }) {
    // Without one the bot plays on, by simpler rules (`menu::bots`).
    const fetched = nets.map(async (path) => {
        try {
            const reply = await fetch(path);
            return reply.ok ? [path, new Uint8Array(await reply.arrayBuffer())] : null;
        } catch {
            return null;
        }
    });
    self.files = (await Promise.all(fetched)).filter((file) => file);
    self.game = game;
    await init({ module_or_path: program });
    for (const data of early) self.onmessage({ data });
}
