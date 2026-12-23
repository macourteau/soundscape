import type { AmountControl } from '../state/controls';
import { outOf100 } from '../words';
import { usePage } from '../page';
import { useControl, useIsPlaying } from './hooks';
import { Slider } from './Slider';

interface SettingProps extends Omit<React.ComponentProps<typeof Slider>, 'className'> {
  name: string;
  /** The value beside the name, in words. */
  shown: string;
  className?: string;
}

/** A slider with its name and value above it. The value has a place of fixed width. */
export function Setting({ name, shown, className = '', ...slider }: SettingProps) {
  return (
    <div className={`setting-box ${className}`}>
      <span className="name" aria-hidden="true">
        {name}
      </span>
      <span className="value" aria-hidden="true">
        {shown}
      </span>
      <Slider {...slider} />
    </div>
  );
}

interface AmountProps {
  control: AmountControl;
  name: string;
  /** A word for the value. Without it the value is a number. */
  inWords?: (value: number) => string;
  className?: string;
}

/** A setting from 0 to 100. */
export function AmountSetting({ control, name, inWords, className = '' }: AmountProps) {
  const { model } = usePage();
  const isPlaying = useIsPlaying();
  const amount = useControl((controls) => controls[control]);
  const value = amount === undefined ? undefined : amount / 1000;
  const describe = (value: number) =>
    inWords ? `${inWords(value)}, ${outOf100(value)}` : outOf100(value);
  return (
    <Setting
      name={name}
      label={name}
      className={className}
      shown={value === undefined ? '' : (inWords?.(value) ?? String(Math.round(value * 100)))}
      values={value === undefined ? undefined : [value]}
      describe={describe}
      sounding={() => (isPlaying ? value : undefined)}
      onChange={([value]) => {
        const change = { [control]: Math.round(value * 1000) };
        model.setControl(change as Record<AmountControl, number>);
      }}
    />
  );
}
