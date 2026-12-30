import { Check, Unplug } from "lucide-react";
import { useState } from "react";
import { call, errorText, type Friend, type Trouble } from "./api";
import { Fail, IpNote, Title } from "./parts";

const HERE: Partial<Record<Trouble, string>> = {
  blocked: "The network you are on seems to block direct connections. Offices, schools, hotels and some VPNs do.",
  strict: "The network you are on makes direct connections hard. A VPN, a phone hotspot or an office network often does.",
};

/** Why chats and calls with this friend have to wait, and what may help. */
export function NoWay({ f, why }: { f: Friend; why: Trouble }) {
  const [error, setError] = useState("");
  if (why === "agree") return (
    <section className="noway stack">
      <Title icon={Unplug}>{`Connect to ${f.name} again?`}</Title>
      <p>You hid your IP address before. Chats and calls now only go straight from your computer to your friend's.</p>
      <IpNote />
      <div className="row"><button className="main" onClick={() => void call("set_friend", { id: f.id, agreed: true }).catch((e) => setError(errorText(e)))}><Check />Agree and connect</button></div>
      <Fail text={error} />
    </section>
  );
  if (why === "old") return (
    <section className="noway stack">
      <Title icon={Unplug}>{`${f.name} needs the new NotBadChat`}</Title>
      <p>Chats and calls now only go straight between your computers, and their version can't do that yet. Your messages wait here until they update.</p>
    </section>
  );
  if (why === "helper") return (
    <section className="noway stack">
      <Title icon={Unplug}>Can't look for friends right now</Title>
      <p>Your internet may be off. If other things work, the free helper that lets friends find each other may be down or blocked on this network. NotBadChat keeps trying.</p>
    </section>
  );
  return (
    <section className="noway stack">
      <Title icon={Unplug}>{`No direct connection to ${f.name}`}</Title>
      <p>{HERE[why] ?? "Something between your two computers is in the way. It can be on either side."}</p>
      <ul>
        <li><b>VPN:</b> turn it off on both computers, or set it to leave NotBadChat out.</li>
        <li><b>Network:</b> try another one. Home internet works best.</li>
        <li><b>Firewall:</b> allow NotBadChat in your firewall or antivirus app.</li>
      </ul>
      <small>Your messages wait here, and NotBadChat keeps trying.</small>
    </section>
  );
}
