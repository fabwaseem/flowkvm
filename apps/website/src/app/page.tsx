import { Bento } from "@/components/bento";
import { Download } from "@/components/download";
import { Everything } from "@/components/everything";
import { Faq, FinalCta, Footer, OpenSource } from "@/components/faq";
import { Hero, WorksWith } from "@/components/hero";
import { HowItWorks } from "@/components/how";
import { Nav } from "@/components/nav";
import { SmoothScroll } from "@/components/smooth-scroll";
import { Phone } from "@/components/phone";
import { Security } from "@/components/security";

export default function Home() {
  return (
    <>
      <SmoothScroll />
      <Nav />
      <main>
        <Hero />
        <WorksWith />
        <Bento />
        <HowItWorks />
        <Everything />
        <Phone />
        <Security />
        <Download />
        <OpenSource />
        <Faq />
        <FinalCta />
      </main>
      <Footer />
    </>
  );
}
