import type { ButtonHTMLAttributes } from 'react'

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'default' | 'outline' | 'ghost' | 'danger'
}

export function Button({ variant = 'outline', className = '', type = 'button', ...props }: Props) {
  return <button type={type} className={`button button-${variant} ${className}`} {...props} />
}
