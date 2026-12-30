import { CloudOff, HardDrive, Link, Phone, Route, Server, TriangleAlert, Users, Waypoints, type LucideIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { call, type State } from "./api";
import { AiIcon, Dialog, Title } from "./parts";

const Row = ({ icon: I, who, children }: { icon: LucideIcon; who: string; children: ReactNode }) => <li><I /><span><b>{who}</b><small>{children}</small></span></li>;

/** What the app does and who can see what, in plain words. Change it whenever README's "What it protects" changes. */
export function How({ onClose }: { onClose: () => void }) {
  const [hide, setHide] = useState(false);
  useEffect(() => void call<State>("state").then((s) => setHide(s.hide_ip), () => {}), []);
  return (
    <Dialog title="How it works" onClose={onClose}>
      <section className="stack">
        <Title icon={Route}>App to app</Title>
        <div className="routes" role="img" aria-label="Your app reaches your friend's app straight, or through a relay">
          {!hide && <div><i>You</i><hr /><i>Friend</i></div>}
          <div><i>You</i><hr /><em>Relay</em><hr /><i>Friend</i></div>
        </div>
        <p>{hide ? "You hide your IP address, so messages and calls always go through a public relay. Only your two apps can read them." : "Messages and calls go straight to your friend's app when they can, and through a public relay when they can't. Either way, only your two apps can read them."}</p>
      </section>
      <section className="stack">
        <Title icon={HardDrive}>On your computer</Title>
        <p>Your chats are saved here, encrypted. Your friend has their own copy, and there is no other. If you lose this computer, only a backup brings them back. A message to someone offline waits here until you are both online.</p>
      </section>
      <section className="stack">
        <Title icon={Users}>Who can see what</Title>
        <ul className="sees">
          <Row icon={CloudOff} who="The makers of NotBadChat">Nothing. There is no NotBadChat server.</Row>
          <Row icon={Users} who="Your friends">What you send them, your name, email and photo, and when you are online. {hide ? "Not your IP address, unless they saw it before you hid it." : "Your IP address too."}</Row>
          <Row icon={Link} who="Anyone with your invite link">Your name and when you are online{hide ? "" : ", and maybe your IP address"}. Your email and photo only once you accept them.</Row>
          <Row icon={Waypoints} who="iroh, who run the relay">Your IP address, and which apps look for each other and connect, and when. Never what you say.</Row>
          <Row icon={Phone} who="Cloudflare and Google">{hide ? "Nothing from you, while you hide your IP address." : "Your IP address when you start or answer a call. They help the two apps find each other."}</Row>
          <Row icon={AiIcon} who="AIs you add in Settings">Only messages to and from that AI, unless you let it read a whole chat.</Row>
          <Row icon={Server} who="GitHub">Your IP address when the app looks for updates.</Row>
        </ul>
        <small>An IP address shows your internet provider and roughly where you are, not your street.</small>
      </section>
      <section className="stack">
        <Title icon={TriangleAlert}>Good to know</Title>
        <p>Names and emails are not checked. To be sure who someone is, click their name and compare the safety number.</p>
        <p>Other programs running on your computer could get at your chats, as with most apps.</p>
        <p>No outside expert has checked the app's security yet. The code is public, so anyone can look.</p>
      </section>
    </Dialog>
  );
}
