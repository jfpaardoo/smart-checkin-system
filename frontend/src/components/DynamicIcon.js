import React from 'react';

const FA_SIZE_MAP = {
  xs: 12,
  sm: 14,
  lg: 18,
  '1x': '1em',
  '2x': 28,
  '3x': 40,
};

export default function DynamicIcon({
  icon: Icon,
  spin = false,
  size = '1em',
  className = '',
  ...props
}) {
  if (!Icon) return null;
  const resolvedSize = FA_SIZE_MAP[size] || size || '1em';
  const hasFaSpin = className.includes('fa-spin');
  const cleanedClass = className.replace(/\bfa-spin\b/g, '').trim();
  const spinClass = spin || hasFaSpin ? 'animate-spin' : '';
  const finalClass = [cleanedClass, spinClass].filter(Boolean).join(' ');

  return (
    <Icon
      size={resolvedSize}
      aria-hidden="true"
      className={finalClass || undefined}
      {...props}
    />
  );
}
