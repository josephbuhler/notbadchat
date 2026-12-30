import { CloudOff, HardDrive, Link, Route, Server, TriangleAlert, Users, Waypoints, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { AiIcon, Dialog, Title } from "./parts";

const Row = ({ icon: I, who, children }: { icon: LucideIcon; who: string; children: ReactNode }) => <li><I /><span><b>{who}</b><small>{children}</small></span></li>;

/** What the app does and who can see what, in plain words. Change it whenever README's "What it protects" changes. */
export function HowText() {
  return (
    <>
      <section className="stack">
        <Title icon={Route}>App to app</Title>
        <div className="routes" role="img" aria-label="Chats and calls go straight to your friend's app. Only introductions go through a helper">
          <div><small>Chats and calls</small><i>You</i><hr /><i>Friend</i></div>
          <div><small>Introductions</small><i>You</i><hr /><em>Helper</em><hr /><i>Friend</i></div>
        </div>
        <p>Messages and calls only go straight to your friend's computer, and only your two apps can read them. If there is no direct way, they wait.</p>
        <p>A free public helper lets the two apps find each other. It passes on friend requests, names and photos, locked so it can't read them. It never carries a chat or a call.</p>
      </section>
      <section className="stack">
        <Title icon={HardDrive}>On your computer</Title>
        <p>Your chats are saved here, encrypted. Your friend has their own copy, and there is no other. If you lose this computer, only a backup brings them back. A message to someone offline waits here until you are both online.</p>
      </section>
      <section className="stack">
        <Title icon={Users}>Who can see what</Title>
        <ul className="sees">
          <Row icon={CloudOff} who="The makers of NotBadChat">Nothing. There is no NotBadChat server.</Row>
          <Row icon={Users} who="Your friends">What you send them, your name, email and photo, and when you are online. Your IP address too, which is how the two computers reach each other.</Row>
          <Row icon={Link} who="Anyone with your invite link">Your name and when you are online. Not your IP address. Your email and photo only once you accept them.</Row>
          <Row icon={Waypoints} who="iroh, who run the helper">Your IP address, and which apps look for each other, and when. Never your chats or calls.</Row>
          <Row icon={AiIcon} who="AIs you add in Settings">Only messages to and from that AI, unless you let it read a whole chat.</Row>
          <Row icon={Server} who="GitHub">Your IP address when the app looks for updates.</Row>
        </ul>
        <small>An IP address shows your internet provider and roughly where you are, not your street. Someone you remove or block gets no new one, but may remember the old one.</small>
      </section>
      <section className="stack">
        <Title icon={TriangleAlert}>Good to know</Title>
        <p>Names and emails are not checked. To be sure who someone is, click their name and compare the safety number.</p>
        <p>Other programs running on your computer could get at your chats, as with most apps.</p>
        <p>No outside expert has checked the app's security yet. The code is public, so anyone can look.</p>
      </section>
    </>
  );
}

/** The same words in their own window, for the welcome screen. Settings opens them on its Privacy page. */
export const How = ({ onClose }: { onClose: () => void }) => <Dialog title="How it works" onClose={onClose}><HowText /></Dialog>;
