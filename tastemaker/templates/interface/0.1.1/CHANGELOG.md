# interface 0.1.1

Require a distinct OutboundPort contract for each outbound adapter. Keep domain services separate from outbound registration.


- Param `exposed`; a listed port's trait is its plain noun.

**.** A port's header scaffolds plain data in and out and the handles the port hands back (traits this file declares), and says the port never takes an adapter's configuration. Fixtures carry the header.
