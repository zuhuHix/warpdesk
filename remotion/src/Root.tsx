import React from 'react';
import { Composition } from 'remotion';
import { HeroSwitch } from './HeroSwitch';
import { AutoWifi } from './AutoWifi';
import { Architecture } from './Architecture';

export const RemotionRoot: React.FC = () => {
  return (
    <>
      <Composition
        id="HeroSwitch"
        component={HeroSwitch}
        durationInFrames={240}
        fps={30}
        width={960}
        height={500}
      />
      <Composition
        id="AutoWifi"
        component={AutoWifi}
        durationInFrames={240}
        fps={30}
        width={960}
        height={440}
      />
      <Composition
        id="Architecture"
        component={Architecture}
        durationInFrames={210}
        fps={30}
        width={960}
        height={420}
      />
    </>
  );
};
